"""Regression cases for named checks and their recorded outcomes."""

import sys
from pathlib import Path
from unittest.mock import Mock

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from orchestrator.verifiers import resolve  # noqa: E402


@pytest.mark.parametrize("passing", [True, False])
def test_pytest_checks_the_candidate(tmp_path: Path, passing: bool) -> None:
    suite = tmp_path / "tools/orchestrator/tests"
    suite.mkdir(parents=True)
    (suite / "test_candidate.py").write_text(f"def test_result():\n    assert {passing}\n")
    verify = resolve({"id": "test", "operation": "local_gates", "verification": ["pytest-orchestrator"]})
    checks = verify(Mock(), tmp_path)
    if checks[0]["status"] == "not_run":
        pytest.skip(checks[0]["detail"])
    assert checks[0]["ok"] is passing, checks
    assert {row["kind"] for row in checks if row["ok"]} == (
        {"pytest-orchestrator", "gate_result"} if passing else set()
    )


def test_unimplemented_check_blocks_acceptance(tmp_path: Path) -> None:
    verify = resolve({"id": "test", "operation": "local_gates", "verification": ["release-public-smoke"]})
    [check] = verify(Mock(), tmp_path)
    assert check["status"] == "not_run" and not check["ok"]
