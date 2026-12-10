"""Version probe contracts for actual or missing harness executables."""

import json
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import arch_canary  # noqa: E402
from harness.installer import Harness  # noqa: E402


@pytest.mark.parametrize(
    ("program", "pin", "expected"),
    [
        (None, None, {"outcome": "not_run", "detail": "opencode missing from PATH"}),
        ("printf 'opencode v2.4.4\n'", "2.4.4", {"outcome": "pass", "version": "2.4.4"}),
        (
            "printf 'opencode v2.4.4\n'",
            "2.4.3",
            {"outcome": "fail", "version": "2.4.4", "detail": "expected 2.4.3"},
        ),
        ("exit 7", None, {"outcome": "fail", "detail": "opencode --version exited 7"}),
    ],
)
def test_client_probe(tmp_path: Path, program: str | None, pin: str | None, expected: dict[str, str]) -> None:
    if program is not None:
        binary = tmp_path / "opencode"
        binary.write_text(f"#!/bin/sh\n{program}\n", encoding="utf-8")
        binary.chmod(0o700)
    assert arch_canary._probe_client("opencode", pin, {"PATH": str(tmp_path)}) == expected


@pytest.mark.parametrize("native_outcome", ["pass", "fail", "not_run", "blocked"])
def test_canary_requires_native_discovery_from_each_client(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, native_outcome: str
) -> None:
    (tmp_path / "package.json").write_text('{"version":"9.1.0"}', encoding="utf-8")
    monkeypatch.setattr(arch_canary, "_probe_client", lambda *_: {"outcome": "pass"})
    monkeypatch.setattr(
        arch_canary,
        "_call",
        lambda *args, **kwargs: subprocess.CompletedProcess(args, 0, json.dumps({"capabilities": {"A": "pass"}}), ""),
    )
    monkeypatch.setattr(
        arch_canary,
        "_mr",
        lambda *args, **kwargs: subprocess.CompletedProcess(args, 0, "{}", ""),
    )
    targets = {}

    def native(harness: Harness, project: Path, source: Path, env: dict[str, str]) -> dict[str, str]:
        assert source == tmp_path
        assert Path(env["HOME"]).is_dir()
        targets[harness] = project
        return {"outcome": native_outcome if harness == Harness.OPENCODE else "pass"}

    monkeypatch.setattr(arch_canary, "_native_discovery", native)
    report = arch_canary.run_canary(tmp_path, "local-test", {})

    assert set(targets) == set(Harness)
    assert targets[Harness.GROK_BUILD].name != Harness.GROK_BUILD
    assert report["harnesses"]["opencode"]["level_a"]["outcome"] == "pass"
    assert report["harnesses"]["opencode"]["level_b"]["outcome"] == native_outcome
    assert report["outcome"] == ("pass" if native_outcome == "pass" else "fail")


def test_native_doctor_pass_requires_a_level_b_check() -> None:
    doctor = subprocess.CompletedProcess(["doctor"], 0, json.dumps({"capabilities": {"B": "pass"}, "checks": []}), "")
    assert arch_canary._doctor_result(doctor, "B")["outcome"] == "fail"


def test_optional_benchmark_does_not_change_client_promotion_verdict(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    (tmp_path / "package.json").write_text('{"version":"9.1.0"}', encoding="utf-8")
    monkeypatch.setattr(arch_canary, "_probe_client", lambda *_: {"outcome": "pass"})
    monkeypatch.setattr(arch_canary, "_native_discovery", lambda *_: {"outcome": "pass"})

    def call(script: str, *args: str, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
        if script == "benchmark_hooks.py":
            assert args == ("--runtime", str(Path(env["HOME"]) / ".machineroom"))
            return subprocess.CompletedProcess(
                args, 1, "", "sessionStart: command does not point to the installed hook"
            )
        return subprocess.CompletedProcess(args, 0, '{"capabilities":{"A":"pass"}}', "")

    monkeypatch.setattr(arch_canary, "_call", call)
    monkeypatch.setattr(
        arch_canary,
        "_mr",
        lambda *args, **kwargs: subprocess.CompletedProcess(args, 0, "{}", ""),
    )
    report = arch_canary.run_canary(tmp_path, "local-test", {}, benchmark_hooks=True)
    assert report["hook_benchmark"]["outcome"] == "fail"
    assert report["outcome"] == "pass"


def test_grok_user_discovery_uses_its_level_b_result() -> None:
    discovery = {"level": "B", "outcome": "pass", "id": "grok-build-native-discovery"}
    report = {
        "capabilities": {"A": "fail", "B": "pass"},
        "checks": [{"level": "A", "outcome": "fail"}, discovery],
    }
    doctor = subprocess.CompletedProcess(["doctor"], 1, json.dumps(report), "")
    assert arch_canary._doctor_result(doctor, "B") == {"outcome": "pass", "checks": [discovery]}
