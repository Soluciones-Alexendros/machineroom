"""staging/offline.py: qué ejecuta, qué conserva y cómo falla, sin lanzar pytest ni semgrep."""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.staging import offline  # noqa: E402

REPORTS = ("junit.xml", "results.sarif", "ci-gate.json")


@pytest.fixture
def calls(monkeypatch: pytest.MonkeyPatch) -> list[list[str]]:
    seen: list[list[str]] = []

    def run(argv: list[str], *, cwd: Path, check: bool) -> None:
        seen.append(argv)
        if "--output" in argv:
            Path(argv[argv.index("--output") + 1]).write_text('{"runs": []}', encoding="utf-8")

    monkeypatch.setattr(subprocess, "run", run)
    monkeypatch.setattr(shutil, "which", lambda _name: "/usr/bin/semgrep")
    return seen


def test_self_audit_runs_the_suites_and_semgrep(tmp_path: Path, calls: list[list[str]]) -> None:
    assert offline.main(["--repo", str(tmp_path)]) == 0
    assert [argv[2] if argv[0] == sys.executable else argv[0] for argv in calls] == [
        "pytest",
        "/usr/bin/semgrep",
        "pytest",
    ]
    gate = json.loads((tmp_path / "reports" / "ci-gate.json").read_text(encoding="utf-8"))
    assert set(gate["allowed_skips"]) == {name for name, need in gate["needs"].items() if need["result"] == "skipped"}
    assert set(gate["required_jobs"]) == set(gate["needs"])


def test_other_repos_do_not_run_our_suites(tmp_path: Path, calls: list[list[str]]) -> None:
    assert offline.main(["--repo", str(tmp_path), "--skip-pytest"]) == 0
    assert [argv[0] for argv in calls] == ["/usr/bin/semgrep"]
    assert not (tmp_path / "reports" / "junit.xml").exists()


def test_real_reports_are_never_replaced(tmp_path: Path, calls: list[list[str]]) -> None:
    (tmp_path / "reports").mkdir()
    for name in REPORTS:
        (tmp_path / "reports" / name).write_text("real", encoding="utf-8")
    offline.stage(tmp_path)
    assert calls == []
    assert {(tmp_path / "reports" / name).read_text(encoding="utf-8") for name in REPORTS} == {"real"}


def test_failures_have_their_own_exit_code(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    assert offline.main(["--repo", str(tmp_path / "no")]) == 2
    assert "not a directory" in capsys.readouterr().err

    def run(argv: list[str], **_kwargs: object) -> None:
        raise subprocess.CalledProcessError(1, argv)

    monkeypatch.setattr(subprocess, "run", run)
    assert offline.main(["--repo", str(tmp_path)]) == 1
    assert "command failed" in capsys.readouterr().err
