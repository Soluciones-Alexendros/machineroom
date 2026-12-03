"""Version probe contracts for actual or missing harness executables."""

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness.arch_canary import _probe_client  # noqa: E402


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
    assert _probe_client("opencode", pin, {"PATH": str(tmp_path)}) == expected
