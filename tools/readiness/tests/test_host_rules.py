"""ADR-0024 host equivalence: only the canon host gets the reusable/AGENTS rule."""

from __future__ import annotations

import json
from pathlib import Path

from readiness.adapters.ci_gate import CiGateAdapter
from readiness.adapters.structure import StructureAdapter
from readiness.host_rules import canon_host, is_canon_host


def _repo(parent: Path, name: str, *, agents: bool, invokes_reusable: bool = True) -> Path:
    root = parent / name
    workflows = root / ".github" / "workflows"
    workflows.mkdir(parents=True)
    (root / "README.md").write_text("# Fixture\n", encoding="utf-8")
    invocation = (
        "      - uses: ./.github/workflows/reusable-node.yml\n"
        if invokes_reusable
        else ""
    )
    (workflows / "ci.yml").write_text(
        "name: ci\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n" + invocation,
        encoding="utf-8",
    )
    (workflows / "reusable-node.yml").write_text(
        "name: reusable\non: workflow_call\n", encoding="utf-8"
    )
    if agents:
        (root / "AGENTS.md").write_text(
            "This repository complies with the fleet contract.\n", encoding="utf-8"
        )
    return root


def _stage_gate(root: Path) -> None:
    reports = root / "reports"
    reports.mkdir()
    document = {
        "schema_version": 1,
        "needs": {"build": {"result": "success"}},
        "required_jobs": ["build", "caller-reusable-path"],
        "allowed_skips": [],
        "hold": False,
    }
    (reports / "ci-gate.json").write_text(json.dumps(document), encoding="utf-8")


def test_canon_host_name_comes_from_fleet_config() -> None:
    assert canon_host() == "machineroom"


def test_host_structure_requires_agents_compliance(tmp_path: Path) -> None:
    host = _repo(tmp_path / "ok", "machineroom", agents=True)
    assert is_canon_host(host)
    result = StructureAdapter().run(host)
    assert result.status == "PASS", result
    assert result.evidence["host_agents"] is True

    missing = _repo(tmp_path / "missing", "machineroom", agents=False)
    assert is_canon_host(missing)
    denied = StructureAdapter().run(missing)
    assert denied.status == "FAIL", denied
    assert "agents" in denied.reason

    consumer = _repo(tmp_path / "consumer", "product", agents=False)
    assert not is_canon_host(consumer)
    assert StructureAdapter().run(consumer).status == "PASS"


def test_host_ci_gate_uses_local_reusable_equivalence(tmp_path: Path) -> None:
    host = _repo(tmp_path / "host", "machineroom", agents=True)
    _stage_gate(host)
    result = CiGateAdapter().run(host)
    assert result.status == "PASS", result
    assert result.evidence["host_equivalence"] == "caller-reusable-path"

    consumer = _repo(tmp_path / "consumer", "product", agents=False)
    _stage_gate(consumer)
    denied = CiGateAdapter().run(consumer)
    assert denied.status == "FAIL", denied
    assert "caller-reusable-path" in denied.reason


def test_host_ci_gate_still_fails_without_reusable_invocation(tmp_path: Path) -> None:
    host = _repo(tmp_path / "host", "machineroom", agents=True, invokes_reusable=False)
    _stage_gate(host)
    result = CiGateAdapter().run(host)
    assert result.status == "FAIL", result
    assert "caller-reusable-path" in result.reason
