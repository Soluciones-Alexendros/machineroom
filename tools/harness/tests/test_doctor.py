"""Unified doctor shim: the Python entry point only delegates to ``mr doctor``.

Rust integration tests (``runtime/tests/doctor.rs``) own the diagnostic matrix
and the frozen JSON schema; this file proves the transitional CLI still
propagates arguments, JSON and exit codes unchanged.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import jsonschema
import pytest

ROOT = Path(__file__).resolve().parents[3]
SHIM = ROOT / "tools/harness/doctor.py"

_FAKE = """#!/bin/sh
printf '%s\\n' "$@" > "$FAKE_ARGS"
if [ "${FAKE_EXIT:-0}" != "0" ]; then
  printf 'boom\\n' >&2
  exit "$FAKE_EXIT"
fi
printf '%s\\n' '{"schema_version": 1, "outcome": "pass", "checks": [], "reasons": []}'
"""


def _fake_mr(tmp_path: Path) -> Path:
    binary = tmp_path / "mr"
    binary.write_text(_FAKE, encoding="utf-8")
    binary.chmod(0o755)
    return binary


def _run(tmp_path: Path, binary: Path, args: list[str], exit_code: int = 0) -> subprocess.CompletedProcess[str]:
    home = tmp_path / "home"
    home.mkdir(exist_ok=True)
    environment = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(home / ".config"),
        "MR_BIN": str(binary),
        "FAKE_ARGS": str(tmp_path / "args.txt"),
        "FAKE_EXIT": str(exit_code),
    }
    return subprocess.run(
        [sys.executable, str(SHIM), *args],
        cwd=tmp_path,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
        timeout=15,
    )


def test_shim_forwards_every_flag_to_native_doctor(tmp_path: Path) -> None:
    call = _run(
        tmp_path,
        _fake_mr(tmp_path),
        [
            "--harness",
            "opencode",
            "--target",
            "project",
            "--source",
            "source",
            "--native",
            "--full",
            "--home",
            "home",
            "--check-home",
            "--expected-version",
            "1.2.3",
            "--json",
        ],
    )
    assert call.returncode == 0, call.stderr
    assert call.stderr == ""
    assert json.loads(call.stdout)["outcome"] == "pass"
    forwarded = (tmp_path / "args.txt").read_text(encoding="utf-8").splitlines()
    assert forwarded == [
        "doctor",
        "--harness",
        "opencode",
        "--target",
        "project",
        "--source",
        "source",
        "--home",
        "home",
        "--expected-version",
        "1.2.3",
        "--full",
        "--native",
        "--check-home",
        "--json",
    ]


def test_shim_propagates_nonzero_exit_and_stderr(tmp_path: Path) -> None:
    call = _run(tmp_path, _fake_mr(tmp_path), ["--json"], exit_code=3)
    assert call.returncode == 3
    assert call.stdout == ""
    assert call.stderr == "boom\n"


def test_shim_defaults_to_all_and_current_directory(tmp_path: Path) -> None:
    call = _run(tmp_path, _fake_mr(tmp_path), [])
    assert call.returncode == 0, call.stderr
    forwarded = (tmp_path / "args.txt").read_text(encoding="utf-8").splitlines()
    assert forwarded == ["doctor", "--harness", "all", "--target", "."]


@pytest.mark.skipif(
    not (os.environ.get("MR_TEST_RUST_BIN") or ""),
    reason="native mr binary is built by cargo (runtime-rust CI job); Rust integration tests cover the same matrix",
)
def test_shim_matches_the_native_binary(tmp_path: Path) -> None:
    native = Path(os.environ["MR_TEST_RUST_BIN"])
    args = ["--source", str(ROOT), "--target", str(ROOT), "--harness", "all", "--json"]
    environment = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(tmp_path / "home"),
        "XDG_CONFIG_HOME": str(tmp_path / "home/.config"),
        "MR_BIN": str(native),
    }
    (tmp_path / "home").mkdir()
    direct = subprocess.run(
        [str(native), "doctor", *args],
        cwd=tmp_path,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
        timeout=60,
    )
    delegated = subprocess.run(
        [sys.executable, str(SHIM), *args],
        cwd=tmp_path,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
        timeout=60,
    )
    assert delegated.returncode == direct.returncode
    assert delegated.stderr == direct.stderr
    report = json.loads(direct.stdout)
    assert json.loads(delegated.stdout) == report
    schema = json.loads(
        (ROOT / "tools" / "contracts" / "schemas" / "harness-report.schema.json").read_text(encoding="utf-8")
    )
    jsonschema.validate(report, schema)
