"""Activated adapters: PASS/FAIL/ERROR fixtures; inactive stay UNKNOWN."""

from __future__ import annotations

import json
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.adapters import ACTIVATED_ADAPTERS, INACTIVE_ADAPTERS  # noqa: E402
from readiness.adapters.ci_gate import CiGateAdapter  # noqa: E402
from readiness.adapters.cyclonedx import CycloneDxAdapter  # noqa: E402
from readiness.adapters.junit import JUnitAdapter  # noqa: E402
from readiness.adapters.sarif import SarifAdapter  # noqa: E402
from readiness.adapters.skills import SkillsAdapter  # noqa: E402
from readiness.adapters.structure import StructureAdapter  # noqa: E402
from readiness.runner import evidence_document, run_adapters  # noqa: E402

FIXTURES = Path(__file__).parent / "fixtures"
SECRET = "ghp_abcdefghijklmnopqrstuvwxyz0123456789"


def _plant(tmp: Path, *parts: str, src: Path) -> Path:
    dest = tmp.joinpath(*parts)
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy(src, dest)
    return tmp


def test_activated_have_three_fixtures() -> None:
    for adapter in ACTIVATED_ADAPTERS:
        folder = FIXTURES / adapter.adapter_id
        assert folder.is_dir(), adapter.adapter_id
        names = {p.name for p in folder.iterdir()}
        if adapter.adapter_id == "skills":
            assert {"pass", "fail", "error"}.issubset(names)
            for case in ("pass", "fail", "error"):
                assert (folder / case / "frontmatter.md").is_file()
        else:
            assert any(n.startswith("pass.") for n in names)
            assert any(n.startswith("fail.") for n in names)
            assert any(n.startswith("error.") for n in names)


def test_structure_pass_fail_error(tmp_path: Path) -> None:
    adapter = StructureAdapter()
    for status, name in (("PASS", "pass.json"), ("FAIL", "fail.json"), ("ERROR", "error.json")):
        root = tmp_path / status.lower()
        root.mkdir()
        shutil.copy(FIXTURES / "structure" / name, root / "structure-report.json")
        result = adapter.run(root)
        assert result.status == status
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_ci_gate_pass_fail_error(tmp_path: Path) -> None:
    adapter = CiGateAdapter()
    for status, name in (("PASS", "pass.json"), ("FAIL", "fail.json"), ("FAIL", "error.json")):
        root = _plant(tmp_path / f"ci-{status.lower()}-{name}", "reports/ci-gate.json", src=FIXTURES / "ci-gate" / name)
        result = adapter.run(root)
        assert result.status == status, (status, result.reason)
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_junit_pass_fail_error(tmp_path: Path) -> None:
    adapter = JUnitAdapter()
    for status, name in (("PASS", "pass.xml"), ("FAIL", "fail.xml"), ("ERROR", "error.xml")):
        root = _plant(tmp_path / status.lower(), "junit.xml", src=FIXTURES / "junit" / name)
        result = adapter.run(root)
        assert result.status == status
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_sarif_pass_fail_error(tmp_path: Path) -> None:
    adapter = SarifAdapter()
    for status, name in (("PASS", "pass.sarif"), ("FAIL", "fail.sarif"), ("ERROR", "error.sarif")):
        root = _plant(tmp_path / status.lower(), "results.sarif", src=FIXTURES / "sarif" / name)
        result = adapter.run(root)
        assert result.status == status
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_cyclonedx_pass_fail_error(tmp_path: Path) -> None:
    adapter = CycloneDxAdapter()
    for status, name in (("PASS", "pass.json"), ("FAIL", "fail.json"), ("ERROR", "error.json")):
        root = _plant(tmp_path / status.lower(), "bom.json", src=FIXTURES / "cyclonedx" / name)
        result = adapter.run(root)
        assert result.status == status, (status, result.reason)
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_skills_pass_fail_error(tmp_path: Path) -> None:
    adapter = SkillsAdapter()
    for status in ("PASS", "FAIL", "ERROR"):
        # Fixtures store frontmatter.md (not SKILL.md) so skill_spec catalog
        # does not treat them as skills outside skills/.
        src = FIXTURES / "skills" / status.lower() / "frontmatter.md"
        root = tmp_path / status.lower()
        dest = root / "skills" / "demo" / "SKILL.md"
        dest.parent.mkdir(parents=True)
        shutil.copy(src, dest)
        result = adapter.run(root)
        assert result.status == status, (status, result.reason)
        assert SECRET not in result.reason
        assert SECRET not in json.dumps(result.evidence)


def test_inactive_never_pass(tmp_path: Path) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    for adapter in INACTIVE_ADAPTERS:
        result = adapter.run(root)
        assert result.activated is False
        assert result.status in {"UNKNOWN", "ERROR"}
        assert result.status != "PASS"


def test_evidence_document_redacts_secrets(tmp_path: Path) -> None:
    root = _plant(tmp_path, "junit.xml", src=FIXTURES / "junit" / "error.xml")
    results = run_adapters(root, offline=True)
    doc = evidence_document(root, results, commit_sha="abc")
    blob = json.dumps(doc)
    assert SECRET not in blob
    assert "ghp_" not in blob
