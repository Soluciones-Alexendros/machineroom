#!/usr/bin/env python3
"""Coverage ratchet: no file may lose coverage against the versioned baseline.

Reads the reports that ``scripts/coverage.sh`` leaves in ``.coverage-reports/``:

- ``python.json``: ``coverage json`` (lines and branches per file);
- ``runtime.json`` and ``ui.json``: ``cargo llvm-cov --json`` (lines, functions
  and regions per file).

and compares every file with ``config/coverage-baseline.json``. A metric may
only stay or grow (within ``--tolerance`` points). ``--update`` raises the
baseline to the current values and never lowers a metric.

A lane whose report is missing is ``not_run``, never a pass.

Exit codes: 0 clean, 1 regression, 2 usage or unreadable input, 3 a lane not run.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
BASELINE = "config/coverage-baseline.json"
REPORTS = ".coverage-reports"
LANES = ("python", "runtime", "ui")
# Percentages are stored with two decimals; absorb that rounding in comparisons.
ROUNDING = 0.01

Metrics = dict[str, float]
Lane = dict[str, Metrics]
# Measurable items per file and metric (statements, branches, functions, regions).
Counts = dict[str, dict[str, int]]


@dataclass(frozen=True)
class Regression:
    lane: str
    path: str
    metric: str
    baseline: float
    current: float

    def render(self) -> str:
        return f"{self.lane}: {self.path}: {self.metric} {self.current:.2f}% < baseline {self.baseline:.2f}%"


def _percent(covered: float, total: float) -> float:
    return round(100.0 * covered / total, 2) if total else 100.0


def python_metrics(report: dict[str, Any], root: Path) -> tuple[Lane, Counts]:
    lane: Lane = {}
    counts: Counts = {}
    for raw_path, data in report["files"].items():
        summary = data["summary"]
        path = _relative(raw_path, root)
        lane[path] = {
            "lines": _percent(summary["covered_lines"], summary["num_statements"]),
            "branches": _percent(summary.get("covered_branches", 0), summary.get("num_branches", 0)),
        }
        counts[path] = {"lines": summary["num_statements"], "branches": summary.get("num_branches", 0)}
    return lane, counts


def llvm_metrics(report: dict[str, Any], root: Path) -> tuple[Lane, Counts]:
    lane: Lane = {}
    counts: Counts = {}
    for data in report["data"]:
        for item in data["files"]:
            summary = item["summary"]
            path = _relative(item["filename"], root)
            metrics = ("lines", "functions", "regions")
            lane[path] = {metric: _percent(summary[metric]["covered"], summary[metric]["count"]) for metric in metrics}
            counts[path] = {metric: summary[metric]["count"] for metric in metrics}
    return lane, counts


def _relative(path: str, root: Path) -> str:
    candidate = Path(path)
    if candidate.is_absolute():
        try:
            return candidate.resolve().relative_to(root.resolve()).as_posix()
        except ValueError:
            return candidate.as_posix()
    return candidate.as_posix()


def load_lane(lane: str, reports: Path, root: Path) -> tuple[Lane, Counts] | None:
    path = reports / f"{lane}.json"
    if not path.is_file():
        return None
    report = json.loads(path.read_text(encoding="utf-8"))
    return python_metrics(report, root) if lane == "python" else llvm_metrics(report, root)


@dataclass(frozen=True)
class Allowance:
    """How far a metric may drop: ``points``, or ``items`` of that file if larger.

    Timing-dependent paths (process supervision, retries) flip a line or a region
    between runs and must not fail the gate.
    """

    points: float = 0.1
    items: int = 3

    def for_count(self, count: int) -> float:
        return max(self.points, 100.0 * self.items / count) if count else self.points


def compare(
    lane: str, baseline: Lane, current: tuple[Lane, Counts], allowance: Allowance, root: Path
) -> list[Regression]:
    values, counts = current
    regressions: list[Regression] = []
    for path, metrics in sorted(baseline.items()):
        now = values.get(path)
        if now is None and not (root / path).exists():
            continue  # deleted file: nothing left to cover; --update prunes it
        for metric, floor in sorted(metrics.items()):
            value = 0.0 if now is None else now.get(metric, 0.0)
            if value + allowance.for_count(counts.get(path, {}).get(metric, 0)) + ROUNDING < floor:
                regressions.append(Regression(lane, path, metric, floor, value))
    return regressions


def raise_baseline(baseline: Lane, current: Lane, root: Path) -> Lane:
    merged: Lane = {path: dict(metrics) for path, metrics in baseline.items() if (root / path).exists()}
    for path, metrics in current.items():
        floor = merged.setdefault(path, {})
        for metric, value in metrics.items():
            floor[metric] = max(floor.get(metric, 0.0), value)
    return dict(sorted(merged.items()))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--reports", type=Path, help=f"default: ROOT/{REPORTS}")
    parser.add_argument("--baseline", type=Path, help=f"default: ROOT/{BASELINE}")
    parser.add_argument("--lane", choices=LANES, action="append", help="lanes to check (default: all)")
    parser.add_argument("--tolerance", type=float, default=0.1, help="allowed drop in points")
    parser.add_argument("--slack", type=int, default=3, help="allowed drop in items per file and metric")
    parser.add_argument("--update", action="store_true", help="raise the baseline to current values")
    args = parser.parse_args(argv)
    if args.tolerance < 0 or args.slack < 0:
        parser.error("--tolerance and --slack must be >= 0")

    root: Path = args.root
    reports: Path = args.reports or root / REPORTS
    baseline_path: Path = args.baseline or root / BASELINE
    lanes: list[str] = args.lane or list(LANES)

    try:
        baseline: dict[str, Lane] = (
            json.loads(baseline_path.read_text(encoding="utf-8")) if baseline_path.is_file() else {}
        )
        current = {lane: load_lane(lane, reports, root) for lane in lanes}
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"coverage-ratchet: unreadable input: {error}", file=sys.stderr)
        return 2

    not_run = [lane for lane, data in current.items() if data is None]
    for lane in not_run:
        print(f"coverage-ratchet: {lane}: not_run (missing {reports / (lane + '.json')})", file=sys.stderr)

    if args.update:
        for lane, data in current.items():
            if data is not None:
                baseline[lane] = raise_baseline(baseline.get(lane, {}), data[0], root)
        baseline_path.parent.mkdir(parents=True, exist_ok=True)
        baseline_path.write_text(json.dumps(baseline, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"coverage-ratchet: baseline updated: {baseline_path}")
        return 3 if not_run else 0

    regressions: list[Regression] = []
    for lane, data in current.items():
        if data is not None:
            allowance = Allowance(args.tolerance, args.slack)
            regressions.extend(compare(lane, baseline.get(lane, {}), data, allowance, root))
    for regression in regressions:
        print(regression.render())
    if regressions:
        print(f"coverage-ratchet: FAIL ({len(regressions)} regressions)", file=sys.stderr)
        return 1
    if not_run:
        return 3
    print("coverage-ratchet: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
