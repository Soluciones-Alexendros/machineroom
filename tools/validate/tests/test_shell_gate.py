"""Deterministic tests for ``mr hook shell-gate --protocol cursor``."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

import pytest

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "tools" / "validate"))

from execution.deny_list import decide_command, load_policy  # noqa: E402
from native_hook import cursor_gate, run_hook  # noqa: E402


def _run_stdin(payload: bytes | str) -> tuple[int, dict[str, Any]]:
    proc = run_hook("shell-gate", "cursor", payload, root=REPO)
    assert proc.returncode == 0, proc.stderr
    out: dict[str, Any] = json.loads(proc.stdout)
    return proc.returncode, out


def test_apt_get_upgrade_is_deny() -> None:
    code, out = _run_stdin(json.dumps({"command": "apt-get upgrade"}))
    assert code == 0
    assert out["permission"] == "deny"
    assert "run_registered" in out["agent_message"]
    assert "local-maintenance" in out["agent_message"]


def test_curl_example_is_ask() -> None:
    code, out = _run_stdin(json.dumps({"command": "curl https://example.com"}))
    assert code == 0
    assert out["permission"] == "ask"


def test_empty_json_object_is_deny_not_allow() -> None:
    code, out = _run_stdin("{}")
    assert code == 0
    assert out["permission"] == "deny"
    assert out["permission"] != "allow"


def test_invalid_json_is_deny_not_allow() -> None:
    code, out = _run_stdin("{not-json")
    assert code == 0
    assert out["permission"] == "deny"
    assert out["permission"] != "allow"


def test_script_does_not_invoke_shell(tmp_path: Path) -> None:
    """If the gate executed the payload, it would create the sentinel file."""
    sentinel = tmp_path / "sentinel"
    cmd = f"touch {sentinel}"
    code, out = _run_stdin(json.dumps({"command": f"sudo {cmd}"}))
    assert code == 0
    assert out["permission"] == "deny"
    assert not sentinel.exists()


def test_curl_help_is_allow() -> None:
    assert cursor_gate("curl --help", root=REPO)["permission"] == "allow"


def test_missing_command_field_is_deny() -> None:
    code, out = _run_stdin(json.dumps({"cwd": "/tmp"}))
    assert code == 0
    assert out["permission"] == "deny"


def test_empty_stdin_is_deny_not_allow() -> None:
    code, out = _run_stdin(b"")
    assert code == 0
    assert out["permission"] == "deny"
    assert out["permission"] != "allow"


def test_non_string_command_is_deny() -> None:
    code, out = _run_stdin(json.dumps({"command": ["apt-get", "upgrade"]}))
    assert code == 0
    assert out["permission"] == "deny"


@pytest.mark.parametrize(
    ("command", "skill_hint"),
    [
        ("sudo pacman -Syu", "local-"),
        ("systemctl restart sshd", "local-"),
        ("rm -rf /tmp/x", "local-"),
        ("mkfs.ext4 /dev/sdz", "local-"),
        ("dd if=/dev/zero of=/tmp/x bs=1M count=1", "local-"),
        ("shutdown -h now", "local-maintenance"),
        ("iptables -F", "local-security"),
        ("ssh user@host", "local-"),
    ],
)
def test_deny_families_point_at_run_registered(command: str, skill_hint: str) -> None:
    code, out = _run_stdin(json.dumps({"command": command}))
    assert code == 0
    assert out["permission"] == "deny"
    assert "run_registered" in out["agent_message"]
    assert skill_hint in out["agent_message"]


@pytest.mark.parametrize(
    "command",
    [
        "rm -rf /tmp/ai-cursor",
        "rm -rf /tmp/test-cursor /tmp/test-pi",
        "rm -rf /tmp/machineroom-install-cursor-1.log",
    ],
)
def test_rm_rf_allowed_tmp_prefixes_is_allow(command: str) -> None:
    code, out = _run_stdin(json.dumps({"command": command}))
    assert code == 0
    assert out["permission"] == "allow"


def test_rm_rf_mixed_tmp_still_deny() -> None:
    code, out = _run_stdin(json.dumps({"command": "rm -rf /tmp/ai-cursor /etc/passwd"}))
    assert code == 0
    assert out["permission"] == "deny"


def test_wget_network_is_ask() -> None:
    code, out = _run_stdin(json.dumps({"command": "wget https://example.com"}))
    assert code == 0
    assert out["permission"] == "ask"


def test_decide_fallback_ask_for_unclassified_match() -> None:
    policy = load_policy(REPO)
    assert decide_command("echo matched-but-unclassified", policy)["permission"] == "ask"


def _hook_matcher() -> re.Pattern[str]:
    config = json.loads((REPO / ".cursor" / "hooks.json").read_text(encoding="utf-8"))
    raw = config["hooks"]["beforeShellExecution"][0]["matcher"]
    return re.compile(raw)


def test_hook_matcher_skips_ordinary_text() -> None:
    matcher = _hook_matcher()
    ordinary = [
        "git status",
        "git commit -m 'update chapter adapter'",
        "echo curly",
        "echo ~/.ssh/config",
        "python3 -c \"open('/home/user/.ssh/config')\"",
        "python -m pytest tools/validate/tests/test_shell_gate.py",
        "npm test",
    ]
    for command in ordinary:
        assert matcher.search(command) is None, command


def test_hook_matcher_covers_host_and_network_commands() -> None:
    matcher = _hook_matcher()
    gated = [
        "apt update",
        "apt-get upgrade",
        "sudo -v",
        "curl --version",
        "rm -rf /tmp/example",
        "ssh host.example",
        "sshd",
        "nc -l 9",
        "systemctl status",
        "dd if=/dev/zero of=/dev/null",
        "nft list ruleset",
        "pacman -Syu",
        "wget https://example.com",
        "mkfs.ext4 /dev/sdb",
        "shutdown -h now",
        "iptables -L",
        "ufw status",
        "scp file host:",
        "dnf upgrade",
        "reboot",
    ]
    for command in gated:
        assert matcher.search(command), command


def test_session_start_emits_additional_context() -> None:
    proc = run_hook(
        "session-start",
        "cursor",
        '{"session_id":"t","is_background_agent":false}',
        root=REPO,
    )
    assert proc.returncode == 0, proc.stderr
    out = json.loads(proc.stdout)
    assert "additional_context" in out
    assert "run_registered" in out["additional_context"]
    assert "AGENTS.md" in out["additional_context"]
    assert out["additional_context"].strip()


def test_native_hook_matches_python_on_shell_gate_cases() -> None:
    policy = load_policy(REPO)
    matcher = policy.matcher
    cases = [
        "apt-get upgrade",
        "curl https://example.com",
        "curl --help",
        "sudo pacman -Syu",
        "systemctl restart sshd",
        "rm -rf /tmp/x",
        "mkfs.ext4 /dev/sdz",
        "dd if=/dev/zero of=/tmp/x bs=1M count=1",
        "shutdown -h now",
        "iptables -F",
        "ssh user@host",
        "rm -rf /tmp/ai-cursor",
        "rm -rf /tmp/test-cursor /tmp/test-pi",
        "rm -rf /tmp/machineroom-install-cursor-1.log",
        "rm -rf /tmp/ai-cursor /etc/passwd",
        "wget https://example.com",
    ]
    for command in cases:
        if matcher.search(command) is None:
            continue
        native = cursor_gate(command, root=REPO)
        python = decide_command(command, policy)
        assert native["permission"] == python["permission"], command
