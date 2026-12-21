"""plan_runtime.py: which binary may act as the Rust worker and how its answers are read."""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import plan_runtime  # noqa: E402


def _worker(monkeypatch: pytest.MonkeyPatch, path: Path | str) -> None:
    monkeypatch.setenv("MR_PLAN_CORE", str(path))


def test_disabled_without_configuration(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("MR_PLAN_CORE", raising=False)
    assert plan_runtime.worker() is None
    with pytest.raises(ValueError, match="disabled"):
        plan_runtime.call("waves")


def test_only_an_executable_elf_named_mr_is_accepted(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    binary = tmp_path / "mr"
    _worker(monkeypatch, "bin/mr")
    with pytest.raises(ValueError, match="absolute path"):
        plan_runtime.worker()
    _worker(monkeypatch, binary)
    with pytest.raises(ValueError, match="executable mr binary"):
        plan_runtime.worker()
    binary.write_bytes(b"\x7fELF")
    with pytest.raises(ValueError, match="executable mr binary"):
        plan_runtime.worker()
    binary.chmod(0o700)
    assert plan_runtime.command("mode") == [str(binary), "mode"]
    other = binary.with_name("other")
    binary.rename(other)
    _worker(monkeypatch, other)
    with pytest.raises(ValueError, match="executable mr binary"):
        plan_runtime.worker()
    binary.write_text("#!/bin/sh\n", encoding="utf-8")
    binary.chmod(0o700)
    _worker(monkeypatch, binary)
    with pytest.raises(ValueError, match="ELF"):
        plan_runtime.worker()
    # A pinned process is judged by the program it runs: this one is Python.
    _worker(monkeypatch, f"/proc/{os.getpid()}/exe")
    with pytest.raises(ValueError, match="executable mr binary"):
        plan_runtime.worker()


@pytest.mark.parametrize(
    ("script", "expected"),
    [
        ("import sys; print(sys.stdin.read())", None),
        ("print('not json')", "Expecting value"),
        ("import sys; sys.exit('refused by the worker')", "refused by the worker"),
        ("raise SystemExit(3)", "Rust plan worker failed: waves"),
    ],
)
def test_call_returns_json_or_an_error(monkeypatch: pytest.MonkeyPatch, script: str, expected: str | None) -> None:
    monkeypatch.setattr(plan_runtime, "command", lambda _mode: [sys.executable, "-c", script])
    if expected is None:
        assert plan_runtime.call("waves", tasks=[]) == {"operation": "waves", "tasks": []}
        return
    with pytest.raises(ValueError, match=expected):
        plan_runtime.call("waves")


def test_a_hung_worker_is_reported_as_an_error(monkeypatch: pytest.MonkeyPatch) -> None:
    def hang(*_args: object, **_kwargs: object) -> None:
        raise subprocess.TimeoutExpired("mr", 120)

    monkeypatch.setattr(plan_runtime, "command", lambda _mode: ["mr"])
    monkeypatch.setattr(subprocess, "run", hang)
    with pytest.raises(ValueError, match="timed out"):
        plan_runtime.call("waves")
