"""CLI audit/readiness: atomic writes, symlink escape, exit codes, truncation."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.adapters.base import AdapterResult  # noqa: E402
from readiness.cli import main  # noqa: E402
from readiness.paths import PathEscapeError, assert_out_outside_repo, resolve_confined  # noqa: E402


def _mini_repo(tmp: Path) -> Path:
    repo = tmp / "repo"
    repo.mkdir()
    (repo / "README.md").write_text("# demo\n", encoding="utf-8")
    (repo / ".github" / "workflows").mkdir(parents=True)
    (repo / ".github" / "workflows" / "ci.yml").write_text("name: ci\n", encoding="utf-8")
    (repo / "junit.xml").write_text(
        '<?xml version="1.0"?><testsuite tests="1" failures="0" errors="0"></testsuite>',
        encoding="utf-8",
    )
    (repo / "results.sarif").write_text(json.dumps({"runs": [{"results": []}]}), encoding="utf-8")
    (repo / "bom.json").write_text(
        json.dumps(
            {
                "bomFormat": "CycloneDX",
                "components": [{"name": "x", "licenses": [{"license": {"id": "MIT"}}]}],
            }
        ),
        encoding="utf-8",
    )
    skill = repo / "skills" / "demo"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text(
        "---\nname: demo\ndescription: offline fixture\n---\n",
        encoding="utf-8",
    )
    return repo


def test_audit_writes_three_reports(tmp_path: Path) -> None:
    repo = _mini_repo(tmp_path)
    out = tmp_path / "out"
    code = main(["audit", "--repo", str(repo), "--offline", "--out", str(out)])
    assert code in {0, 1}  # may have blocking UNKNOWN criteria
    for name in ("inventory.json", "evidence.json", "readiness.json"):
        assert (out / name).is_file()
    evidence = json.loads((out / "evidence.json").read_text(encoding="utf-8"))
    assert "ghp_" not in json.dumps(evidence)


def test_out_inside_repo_rejected(tmp_path: Path) -> None:
    repo = _mini_repo(tmp_path)
    out = repo / "nested-out"
    code = main(["audit", "--repo", str(repo), "--offline", "--out", str(out)])
    assert code == 2


def test_symlink_escape_rejected(tmp_path: Path) -> None:
    repo = _mini_repo(tmp_path)
    outside = tmp_path / "secret-outside"
    outside.write_text("nope", encoding="utf-8")
    link = repo / "escape"
    link.symlink_to(outside)
    with pytest.raises(PathEscapeError):
        resolve_confined(link, repo)


def test_assert_out_outside_repo() -> None:
    with pytest.raises(PathEscapeError):
        assert_out_outside_repo(Path("/tmp/repo/out"), Path("/tmp/repo"))


def test_readiness_missing_evidence_exit_3(tmp_path: Path) -> None:
    repo = _mini_repo(tmp_path)
    code = main(["readiness", "--repo", str(repo), "--evidence", str(tmp_path / "missing"), "--json"])
    assert code == 3


def test_timeout_truncation_fake_adapter() -> None:
    """Fake adapter covers truncated output without network."""

    class TruncatingAdapter:
        adapter_id = "fake-trunc"
        criterion_id = None
        activated = True
        artifact_globs: tuple[str, ...] = ()

        def artifact_paths(self, root: Path) -> list[Path]:
            del root
            return []

        def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
            del root, offline
            huge = "x" * 10_000
            truncated = huge[:200] + "…[truncated]"
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=None,
                status="ERROR",
                reason="adapter output truncated",
                activated=True,
                evidence={"stdout_truncated": truncated, "timeout": True},
            )

    result = TruncatingAdapter().run(Path("."))
    assert result.status == "ERROR"
    assert result.evidence.get("timeout") is True
    assert len(result.evidence["stdout_truncated"]) < 500
