"""Shared shell-gate decision engine (Cursor hook + Pi extension data).

The policy lives in ``extensions/machineroom/deny-list.json`` so the same file
ships with the Pi runtime payload and is read by the Cursor hook. Decision order
is deterministic and deny always wins:

1. Every deny rule except ``rm-rf`` (any match denies).
2. A single, plain ``rm -rf``/``rm -fr`` whose absolute paths normalise inside an
   approved ``/tmp`` prefix allows. Shell metacharacters, globs, variables, ``~`` and
   ``..`` disqualify the exception.
3. The ``rm-rf`` deny rule.
4. Outbound network asks, then anything the hook matcher forwarded asks.

Failure modes (``DenyListError`` with ``component``/``function``/``detail``):
missing file, unreadable file, invalid JSON, wrong shape, and invalid regexes.
Every failure is fail-closed: ``decide`` raises and the caller must answer deny.
"""

from __future__ import annotations

import json
import posixpath
import re
import shlex
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from structured_failure import StructuredFailure

COMPONENT = "deny-list"
DENY_LIST_NAME = Path("extensions") / "machineroom" / "deny-list.json"
PERMISSION_DENY = "deny"
PERMISSION_ASK = "ask"
PERMISSION_ALLOW = "allow"
RM_RF_RULE = "rm-rf"
# Characters that let a shell compose, expand or redirect a command: any of them
# disqualifies the rm -rf exception, so the decision matches what sh will run.
SHELL_COMPOSITION = re.compile(r"[;&|`\n\r<>$()*?\[\]{}~\\]")
RM_RF_FLAGS = ("-rf", "-fr")


class DenyListError(StructuredFailure):
    """Structured deny-list failure: component + function + detail."""

    def __init__(self, function: str, detail: str) -> None:
        super().__init__(COMPONENT, function, detail)


@dataclass(frozen=True)
class Rule:
    """One deny rule: stable id, compiled pattern and operator-facing message."""

    rule_id: str
    pattern: re.Pattern[str]
    message: str


@dataclass(frozen=True)
class Policy:
    """Loaded shell-gate policy, ready to decide commands."""

    deny: tuple[Rule, ...]
    network: Rule
    help_or_version: re.Pattern[str]
    tmp_prefixes: tuple[str, ...]
    rm_rf: re.Pattern[str]
    matcher: re.Pattern[str]


def deny_list_path(root: Path) -> Path:
    """Return the policy path for a repository or runtime root."""
    return Path(root).resolve() / DENY_LIST_NAME


def _rule(raw: Any, function: str) -> Rule:
    if not isinstance(raw, dict):
        raise DenyListError(function, f"rule must be an object: {raw!r}")
    rule_id = str(raw.get("id", "")).strip()
    pattern = str(raw.get("pattern", ""))
    message = str(raw.get("message", "")).strip()
    if not rule_id or not pattern or not message:
        raise DenyListError(function, f"rule needs id, pattern and message: {raw!r}")
    try:
        compiled = re.compile(pattern, re.IGNORECASE)
    except re.error as exc:
        raise DenyListError(function, f"invalid regex in rule {rule_id!r}: {exc}") from exc
    return Rule(rule_id, compiled, message)


def _compile_matcher(raw: dict[str, Any], function: str) -> re.Pattern[str]:
    matcher_source = str(raw.get("matcher", "")).strip()
    if not matcher_source:
        raise DenyListError(function, "deny list needs matcher")
    try:
        return re.compile(matcher_source, re.IGNORECASE)
    except re.error as exc:
        raise DenyListError(function, f"invalid matcher: {exc}") from exc


def load_policy(root: Path) -> Policy:
    """Load and validate the policy. Raises ``DenyListError`` on any problem."""
    function = "load_policy"
    path = deny_list_path(root)
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except OSError as exc:
        raise DenyListError(function, f"unreadable deny list: {path}: {exc}") from exc
    except json.JSONDecodeError as exc:
        raise DenyListError(function, f"invalid JSON in {path}: {exc}") from exc
    if not isinstance(raw, dict) or not isinstance(raw.get("deny"), list) or not raw["deny"]:
        raise DenyListError(function, f"deny must be a non-empty list: {path}")
    allow = raw.get("allow")
    if not isinstance(allow, dict):
        raise DenyListError(function, f"allow must be an object: {path}")
    prefixes = allow.get("tmpPrefixes")
    if not isinstance(prefixes, list) or not prefixes or not all(isinstance(p, str) for p in prefixes):
        raise DenyListError(function, "allow.tmpPrefixes must be a non-empty string list")
    help_or_version = str(allow.get("helpOrVersion", "")).strip()
    if not help_or_version:
        raise DenyListError(function, "allow.helpOrVersion is required")
    try:
        help_pattern = re.compile(help_or_version)
    except re.error as exc:
        raise DenyListError(function, f"invalid allow.helpOrVersion: {exc}") from exc
    deny = tuple(_rule(item, function) for item in raw["deny"])
    network = _rule(raw.get("network"), function)
    rm_rf_rule = next((rule for rule in deny if rule.rule_id == "rm-rf"), None)
    if rm_rf_rule is None:
        raise DenyListError(function, "deny list must keep the 'rm-rf' rule for the /tmp exception")
    return Policy(
        deny=deny,
        network=network,
        help_or_version=help_pattern,
        tmp_prefixes=tuple(prefixes),
        rm_rf=rm_rf_rule.pattern,
        matcher=_compile_matcher(raw, function),
    )


def _allow_message() -> str:
    return "Allowed by the shell gate: command matches an explicit exception."


def _rm_rf_only_allowed_tmp(command: str, policy: Policy) -> bool:
    """True only for one plain ``rm -rf``/``rm -fr`` confined to approved /tmp prefixes."""
    if SHELL_COMPOSITION.search(command):
        return False
    try:
        tokens = shlex.split(command, posix=True)
    except ValueError:
        return False
    if len(tokens) < 3 or tokens[0] != "rm" or tokens[1] not in RM_RF_FLAGS:
        return False
    for raw in tokens[2:]:
        if not raw.startswith("/") or ".." in raw.split("/"):
            return False
        normalized = posixpath.normpath(raw)
        if not normalized.startswith(policy.tmp_prefixes):
            return False
    return True


def decide_command(command: str, policy: Policy) -> dict[str, str]:
    """Return ``{permission, user_message, agent_message}`` for one shell command."""
    for rule in policy.deny:
        if rule.rule_id != RM_RF_RULE and rule.pattern.search(command):
            return _deny(command, rule.message)
    if _rm_rf_only_allowed_tmp(command, policy):
        return {
            "permission": PERMISSION_ALLOW,
            "user_message": _allow_message(),
            "agent_message": _allow_message(),
        }
    for rule in policy.deny:
        if rule.rule_id == RM_RF_RULE and rule.pattern.search(command):
            return _deny(command, rule.message)
    if policy.network.pattern.search(command):
        if policy.help_or_version.search(command) and not SHELL_COMPOSITION.search(command):
            return {
                "permission": PERMISSION_ALLOW,
                "user_message": _allow_message(),
                "agent_message": _allow_message(),
            }
        return {
            "permission": PERMISSION_ASK,
            "user_message": f"Network shell requires confirmation: {command[:120]}",
            "agent_message": policy.network.message,
        }
    return {
        "permission": PERMISSION_ASK,
        "user_message": f"Shell gate matched; confirm: {command[:120]}",
        "agent_message": "Command matched the host/network matcher. Prefer run_registered; ask the operator.",
    }


def _deny(command: str, message: str) -> dict[str, str]:
    return {
        "permission": PERMISSION_DENY,
        "user_message": f"Blocked host-mutating or privileged shell: {command[:120]}",
        "agent_message": message,
    }
