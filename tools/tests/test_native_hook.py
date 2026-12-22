"""tools/native_hook.py: qué binario elige y qué hace cuando el hook no responde bien."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import native_hook  # noqa: E402


@pytest.fixture(autouse=True)
def clean_environment(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("MR_BIN", raising=False)
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)


def script(path: Path, body: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    path.chmod(0o755)
    return path


def test_binary_precedence(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    target = script(tmp_path / "target" / "release" / "mr", "")
    monkeypatch.setenv("CARGO_TARGET_DIR", str(tmp_path / "target"))
    assert native_hook.mr_bin(tmp_path) == target
    packaged = script(tmp_path / "bin" / "mr", "")
    assert native_hook.mr_bin(tmp_path) == packaged
    override = script(tmp_path / "otro", "")
    monkeypatch.setenv("MR_BIN", str(override))
    assert native_hook.mr_bin(tmp_path) == override


def test_builds_once_when_the_checkout_can(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    with pytest.raises(FileNotFoundError):
        native_hook.mr_bin(tmp_path)
    (tmp_path / "runtime").mkdir()
    (tmp_path / "runtime" / "Cargo.toml").write_text("", encoding="utf-8")
    built = tmp_path / "runtime" / "target" / "debug" / "mr"
    script(tmp_path / "path" / "cargo", f"/bin/mkdir -p {built.parent} && echo built >{built}")
    monkeypatch.setenv("PATH", str(tmp_path / "path"))
    assert native_hook.mr_bin(tmp_path) == built


@pytest.mark.parametrize(
    ("body", "expected"),
    [("echo mal >&2; exit 4", "mal"), ("exit 4", "mr hook exited 4"), ("echo '[]'", "not a JSON object")],
)
def test_gate_failures_are_errors(tmp_path: Path, body: str, expected: str) -> None:
    script(tmp_path / "bin" / "mr", f"cat >/dev/null\n{body}")
    with pytest.raises(RuntimeError, match=expected):
        native_hook.cursor_gate("ls", root=tmp_path)


def test_gate_answer_and_byte_input(tmp_path: Path) -> None:
    script(tmp_path / "bin" / "mr", "cat")
    assert native_hook.cursor_gate("ls", root=tmp_path) == {"command": "ls"}
    assert native_hook.run_hook("shell-gate", "cursor", b"{}", root=tmp_path).stdout == "{}"
