"""Tests de tools/validate/coverage_ratchet.py (la cobertura solo puede subir)."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

import pytest

RATCHET = Path(__file__).resolve().parents[1] / "coverage_ratchet.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("coverage_ratchet_test", RATCHET)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def python_report(lines: tuple[int, int], branches: tuple[int, int]) -> dict[str, Any]:
    return {
        "files": {
            "tools/a.py": {
                "summary": {
                    "covered_lines": lines[0],
                    "num_statements": lines[1],
                    "covered_branches": branches[0],
                    "num_branches": branches[1],
                }
            }
        }
    }


def llvm_report(root: Path, lines: tuple[int, int]) -> dict[str, Any]:
    entry = {"covered": lines[0], "count": lines[1]}
    return {
        "data": [
            {
                "files": [
                    {
                        "filename": str(root / "runtime/src/a.rs"),
                        "summary": {"lines": entry, "functions": {"covered": 1, "count": 1}, "regions": entry},
                    }
                ]
            }
        ]
    }


def write_reports(root: Path, python: dict[str, Any] | None, runtime: dict[str, Any] | None) -> None:
    reports = root / ".coverage-reports"
    reports.mkdir(exist_ok=True)
    for name, report in (("python", python), ("runtime", runtime)):
        if report is not None:
            (reports / f"{name}.json").write_text(json.dumps(report), encoding="utf-8")


def run(mod: Any, root: Path, *extra: str) -> int:
    lanes = ["--root", str(root), "--lane", "python", "--lane", "runtime"]
    slack = [] if any(arg.startswith("--slack") for arg in extra) else ["--slack", "0"]
    return int(mod.main([*lanes, *slack, *extra]))


def baseline(root: Path) -> dict[str, Any]:
    data: dict[str, Any] = json.loads((root / "config/coverage-baseline.json").read_text(encoding="utf-8"))
    return data


def test_update_writes_relative_paths_and_percentages(tmp_path: Path) -> None:
    mod = load()
    write_reports(tmp_path, python_report((3, 4), (1, 2)), llvm_report(tmp_path, (9, 10)))

    assert run(mod, tmp_path, "--update") == 0

    assert baseline(tmp_path) == {
        "python": {"tools/a.py": {"branches": 50.0, "lines": 75.0}},
        "runtime": {"runtime/src/a.rs": {"functions": 100.0, "lines": 90.0, "regions": 90.0}},
    }


def test_same_coverage_passes(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    mod = load()
    write_reports(tmp_path, python_report((3, 4), (1, 2)), llvm_report(tmp_path, (9, 10)))
    run(mod, tmp_path, "--update")

    assert run(mod, tmp_path) == 0
    assert "coverage-ratchet: OK" in capsys.readouterr().out


def test_lower_branch_coverage_fails_naming_file_and_metric(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    mod = load()
    write_reports(tmp_path, python_report((3, 4), (2, 2)), llvm_report(tmp_path, (9, 10)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, python_report((3, 4), (1, 2)), None)

    assert run(mod, tmp_path) == 1
    assert "python: tools/a.py: branches 50.00% < baseline 100.00%" in capsys.readouterr().out


def source(root: Path) -> None:
    for rel in ("tools/a.py", "runtime/src/a.rs"):
        (root / rel).parent.mkdir(parents=True, exist_ok=True)
        (root / rel).write_text("", encoding="utf-8")


def test_existing_file_missing_from_report_counts_as_zero(tmp_path: Path) -> None:
    mod = load()
    source(tmp_path)
    write_reports(tmp_path, python_report((3, 4), (1, 2)), llvm_report(tmp_path, (9, 10)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, {"files": {}}, None)

    assert run(mod, tmp_path) == 1


def test_deleted_file_leaves_comparison_and_update_prunes_it(tmp_path: Path) -> None:
    mod = load()
    write_reports(tmp_path, python_report((3, 4), (1, 2)), llvm_report(tmp_path, (9, 10)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, {"files": {}}, None)

    assert run(mod, tmp_path) == 0
    run(mod, tmp_path, "--update")
    assert baseline(tmp_path)["python"] == {}


def test_drop_within_tolerance_passes(tmp_path: Path) -> None:
    mod = load()
    write_reports(tmp_path, python_report((1000, 1000), (0, 0)), llvm_report(tmp_path, (9, 10)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, python_report((999, 1000), (0, 0)), None)

    assert run(mod, tmp_path, "--tolerance", "0.1") == 0
    assert run(mod, tmp_path, "--tolerance", "0") == 1


def test_slack_absorbs_a_few_items_of_jitter_per_file(tmp_path: Path) -> None:
    mod = load()
    source(tmp_path)
    write_reports(tmp_path, python_report((3, 4), (2, 2)), llvm_report(tmp_path, (26, 26)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, None, llvm_report(tmp_path, (25, 26)))

    assert run(mod, tmp_path, "--slack", "1") == 0
    assert run(mod, tmp_path, "--slack", "0") == 1


def test_update_never_lowers_a_metric(tmp_path: Path) -> None:
    mod = load()
    source(tmp_path)
    write_reports(tmp_path, python_report((4, 4), (2, 2)), llvm_report(tmp_path, (10, 10)))
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, python_report((1, 4), (0, 2)), llvm_report(tmp_path, (1, 10)))

    run(mod, tmp_path, "--update")

    assert baseline(tmp_path)["python"]["tools/a.py"] == {"branches": 100.0, "lines": 100.0}
    assert baseline(tmp_path)["runtime"]["runtime/src/a.rs"]["lines"] == 100.0


def test_missing_lane_is_not_run_not_pass(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    mod = load()
    write_reports(tmp_path, python_report((3, 4), (1, 2)), None)

    assert run(mod, tmp_path) == 3
    assert "runtime: not_run" in capsys.readouterr().err


def test_missing_lane_still_reports_regressions_first(tmp_path: Path) -> None:
    mod = load()
    write_reports(tmp_path, python_report((4, 4), (2, 2)), None)
    run(mod, tmp_path, "--update")
    write_reports(tmp_path, python_report((1, 4), (2, 2)), None)

    assert run(mod, tmp_path) == 1


def test_unreadable_report_is_usage_error(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / ".coverage-reports").mkdir()
    (tmp_path / ".coverage-reports/python.json").write_text("{", encoding="utf-8")

    assert mod.main(["--root", str(tmp_path), "--lane", "python"]) == 2


def test_negative_tolerance_is_rejected(tmp_path: Path) -> None:
    mod = load()
    with pytest.raises(SystemExit) as exit_info:
        mod.main(["--root", str(tmp_path), "--tolerance", "-1"])
    assert exit_info.value.code == 2


def test_empty_file_counts_as_fully_covered() -> None:
    mod = load()
    assert mod._percent(0, 0) == 100.0
