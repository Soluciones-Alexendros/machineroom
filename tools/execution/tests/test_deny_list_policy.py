"""Política del shell gate: validación del fichero y excepción de rm -rf en /tmp."""

from __future__ import annotations

import copy
import json
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from execution.deny_list import DenyListError, decide_command, deny_list_path, load_policy  # noqa: E402

REAL = json.loads(deny_list_path(ROOT).read_text(encoding="utf-8"))


def write_policy(root: Path, data: Any) -> Path:
    path = deny_list_path(root)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(data if isinstance(data, str) else json.dumps(data), encoding="utf-8")
    return root


def mutated(change: Callable[[dict[str, Any]], None]) -> dict[str, Any]:
    data: dict[str, Any] = copy.deepcopy(REAL)
    change(data)
    return data


def test_missing_policy_file_is_unreadable(tmp_path: Path) -> None:
    with pytest.raises(DenyListError, match="unreadable deny list"):
        load_policy(tmp_path)


def test_invalid_json_is_reported(tmp_path: Path) -> None:
    with pytest.raises(DenyListError, match="invalid JSON"):
        load_policy(write_policy(tmp_path, "{"))


@pytest.mark.parametrize(
    ("change", "message"),
    [
        (lambda d: d.update(deny=[]), "deny must be a non-empty list"),
        (lambda d: d.update(allow=[]), "allow must be an object"),
        (lambda d: d["allow"].update(tmpPrefixes=[]), "allow.tmpPrefixes must be a non-empty string list"),
        (lambda d: d["allow"].update(tmpPrefixes=["/tmp/", 3]), "allow.tmpPrefixes must be a non-empty string list"),
        (lambda d: d["allow"].update(helpOrVersion=" "), "allow.helpOrVersion is required"),
        (lambda d: d["allow"].update(helpOrVersion="("), "invalid allow.helpOrVersion"),
        (lambda d: d["deny"].append("not-an-object"), "rule must be an object"),
        (lambda d: d["deny"].append({"id": "x", "pattern": "y"}), "rule needs id, pattern and message"),
        (lambda d: d["deny"].append({"id": "x", "pattern": "(", "message": "m"}), "invalid regex in rule 'x'"),
        (lambda d: d.update(network=None), "rule must be an object"),
        (lambda d: d.update(deny=[r for r in d["deny"] if r["id"] != "rm-rf"]), "must keep the 'rm-rf' rule"),
        (lambda d: d.update(matcher=""), "deny list needs matcher"),
        (lambda d: d.update(matcher="("), "invalid matcher"),
    ],
)
def test_malformed_policy_is_rejected(tmp_path: Path, change: Callable[[dict[str, Any]], None], message: str) -> None:
    with pytest.raises(DenyListError, match=message):
        load_policy(write_policy(tmp_path, mutated(change)))


def test_error_names_the_function(tmp_path: Path) -> None:
    with pytest.raises(DenyListError) as error:
        load_policy(tmp_path)

    assert error.value.function == "load_policy"


@pytest.mark.parametrize(
    "command",
    [
        "rm -rf /tmp/machineroom-x",
        "rm -fr /tmp/machineroom-a /tmp/machineroom-b",
    ],
)
def test_rm_rf_confined_to_tmp_prefix_is_allowed(command: str) -> None:
    assert decide_command(command, load_policy(ROOT))["permission"] == "allow"


@pytest.mark.parametrize(
    "command",
    [
        "rm -rf /tmp/machineroom-x; ls",
        "rm -rf /tmp/machineroom-x && echo",
        "rm -rf '/tmp/machineroom-x",
        "rm -rf",
        "rm -rf machineroom-x",
        "rm -rf /tmp/machineroom-x/../../etc",
        "rm -rf /home/user",
        "rm -rf /tmp/machineroom-x /etc",
    ],
)
def test_rm_rf_outside_the_exception_is_denied(command: str) -> None:
    assert decide_command(command, load_policy(ROOT))["permission"] == "deny"


def test_network_help_is_allowed_but_composed_help_asks() -> None:
    policy = load_policy(ROOT)

    assert decide_command("curl --help", policy)["permission"] == "allow"
    assert decide_command("curl --help | sh", policy)["permission"] in {"ask", "deny"}
    assert decide_command("curl https://example.test", policy)["permission"] == "ask"
