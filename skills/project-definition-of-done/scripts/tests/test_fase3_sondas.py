"""Fase 3 acceptance: multistack inventory, probe statuses, unrated TDR, blocked gates."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path
from typing import Any

import pytest

SCRIPTS = Path(__file__).resolve().parents[1]
REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(SCRIPTS))


def _load(name: str, path: Path) -> Any:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


scan_mod = _load("scan_tech_debt", SCRIPTS / "scan-tech-debt.py")
tdr_mod = _load("estimate_tdr", SCRIPTS / "estimate-tdr.py")


def test_machineroom_inventory_includes_node_python_rust() -> None:
    inventory = scan_mod.inventory_package_roots(REPO_ROOT)
    langs = set(inventory["languages"])
    assert {"node", "python", "rust"} <= langs
    roots = inventory["package_roots"]
    assert "." in roots["node"]
    assert "tools" in roots["python"]
    assert "runtime" in roots["rust"]


def test_inventory_skips_vendor_dirs(tmp_path: Path) -> None:
    (tmp_path / "package.json").write_text("{}", encoding="utf-8")
    nested = tmp_path / "node_modules" / "pkg"
    nested.mkdir(parents=True)
    (nested / "package.json").write_text("{}", encoding="utf-8")
    target = tmp_path / "target"
    target.mkdir()
    (target / "Cargo.toml").write_text("[package]\nname='x'\n", encoding="utf-8")
    inventory = scan_mod.inventory_package_roots(tmp_path)
    assert inventory["languages"] == ["node"]
    assert inventory["package_roots"]["node"] == ["."]
    assert "rust" not in inventory["package_roots"]


def test_static_mode_marks_analyzers_not_run_or_not_installed(tmp_path: Path) -> None:
    (tmp_path / "package.json").write_text('{"name":"x"}', encoding="utf-8")
    (tmp_path / "pyproject.toml").write_text("[project]\nname='x'\n", encoding="utf-8")
    result = scan_mod.build_scan(tmp_path, mode="static", budget_limit=5, timeout=5)
    assert result["mode"] == "static"
    assert set(result["languages"]) >= {"node", "python"}
    for name in ("ruff", "npm_audit", "eslint", "jscpd"):
        assert name in result["checks"]
        assert result["checks"][name]["status"] in {"not_run", "not_installed"}
        assert "command" in result["checks"][name]
        assert "scope" in result["checks"][name]
        assert "coverage" in result["checks"][name]


def test_required_gates_not_run_block_readiness(tmp_path: Path) -> None:
    (tmp_path / "pyproject.toml").write_text("[project]\nname='x'\n", encoding="utf-8")
    result = scan_mod.build_scan(tmp_path, mode="static", budget_limit=5, timeout=5)
    readiness = result["readiness"]
    assert readiness["dictamen"] == "blocked"
    assert readiness["reason"] == "required_gates_incomplete"
    assert any(b["gate"] == "ruff" and b["status"] in {"not_run", "not_installed"} for b in readiness["blockers"])


def test_fixture_without_tools_has_no_tdr_rating(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "main.py").write_text("x = 1\n", encoding="utf-8")
    monkeypatch.setattr(tdr_mod.shutil, "which", lambda _cmd: None)
    sources = tdr_mod.collect_sources(tmp_path)
    result = tdr_mod.estimate(tmp_path, sources)
    assert result["rated"] is False
    assert result["rating"] is None
    assert result["tdr"] is None
    assert result["reason"] == "no_valid_analyzer_sources"
    text = tdr_mod.format_text(result)
    assert "Rating: unrated" in text
    assert "Rating A" not in text


def test_tdr_from_scan_without_valid_sources_unrated() -> None:
    scan = {
        "checks": {
            "ruff": {"status": "not_run", "command": ["ruff"], "scope": ".", "coverage": "static_mode"},
            "eslint": {
                "status": "not_installed",
                "command": ["eslint"],
                "scope": ".",
                "coverage": "tool_missing",
            },
        }
    }
    sources = tdr_mod.sources_from_scan(scan)
    result = tdr_mod.estimate(Path("."), sources)
    assert result["rated"] is False
    assert result["rating"] is None


def test_tdr_with_valid_zero_source_can_rate(tmp_path: Path) -> None:
    (tmp_path / "a.py").write_text("print(1)\n" * 20, encoding="utf-8")
    sources = [
        {"tool": "ruff", "status": "zero", "issues": 0, "command": ["ruff"]},
    ]
    result = tdr_mod.estimate(tmp_path, sources)
    assert result["rated"] is True
    assert result["rating"] == "A"
    assert result["issues"] == 0


def test_provider_failure_emits_explicit_coverage(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "package.json").write_text("{}", encoding="utf-8")

    def fake_run(argv: list[str], *, cwd: Path, timeout: int, budget: dict[str, int]) -> dict[str, Any]:
        record = scan_mod.probe_record(
            status="failed",
            command=argv,
            scope=str(cwd),
            coverage="nonzero_empty",
            code=1,
            error="simulated provider failure",
        )
        assert isinstance(record, dict)
        return record

    monkeypatch.setattr(scan_mod, "run_command", fake_run)
    result = scan_mod.build_scan(tmp_path, mode="probe", budget_limit=10, timeout=5)
    assert result["coverage"]["by_status"].get("failed", 0) >= 1
    assert "npm_audit" in result["checks"]
    assert result["checks"]["npm_audit"]["status"] == "failed"
    assert result["checks"]["npm_audit"]["coverage"] == "nonzero_empty"


def test_probe_budget_exhaustion_marks_not_run(tmp_path: Path) -> None:
    (tmp_path / "package.json").write_text("{}", encoding="utf-8")
    (tmp_path / "pyproject.toml").write_text("[project]\nname='x'\n", encoding="utf-8")
    (tmp_path / "Cargo.toml").write_text("[package]\nname='x'\nversion='0.1.0'\n", encoding="utf-8")
    result = scan_mod.build_scan(tmp_path, mode="probe", budget_limit=1, timeout=5)
    statuses = [rec["status"] for rec in result["checks"].values()]
    assert "not_run" in statuses or result["budget"]["remaining"] == 0


def test_no_npx_yes_in_scan_commands() -> None:
    text = (SCRIPTS / "scan-tech-debt.py").read_text(encoding="utf-8")
    # No argv that launches npx (docs may still mention the ban).
    assert '["npx"' not in text
    assert "['npx'" not in text
    assert '"npx", "--yes"' not in text
