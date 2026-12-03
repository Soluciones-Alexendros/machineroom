#!/usr/bin/env python3
"""
Estimate a simple Technical Debt Ratio from linter issues and LOC.
Usage: python3 scripts/estimate-tdr.py [path]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()

SOURCE_SUFFIXES = {".py", ".js", ".ts", ".go", ".rs", ".java"}
SKIP_DIR_NAMES = {"node_modules", "target", "dist", ".git"}


def count_loc() -> int:
    total = 0
    try:
        for path in ROOT.rglob("*"):
            if not path.is_file():
                continue
            if any(part in SKIP_DIR_NAMES for part in path.parts):
                continue
            if path.suffix not in SOURCE_SUFFIXES:
                continue
            try:
                with path.open("r", encoding="utf-8", errors="ignore") as handle:
                    total += sum(1 for _ in handle)
            except OSError:
                continue
    except Exception:
        return 0
    return total


def _run(argv: list[str], timeout: int = 45) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        argv,
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


def count_issues() -> int:
    issues = 0

    try:
        r = _run(["ruff", "check", ".", "--statistics"])
        for line in r.stdout.splitlines():
            part = line.strip().split(None, 1)
            if part and part[0].isdigit():
                issues += int(part[0])
    except Exception:
        pass

    try:
        r = _run(["npx", "eslint", ".", "--format", "json"])
        if r.stdout.strip():
            data = json.loads(r.stdout)
            issues += sum(len(f.get("messages", [])) for f in data)
    except Exception:
        pass

    return issues


def main() -> None:
    loc = count_loc()
    issues = count_issues()
    rem_hours = (issues * 8) / 60
    dev_hours = (loc * 30) / 60
    tdr = (rem_hours / dev_hours * 100) if dev_hours > 0 else 0.0
    rating = "A" if tdr <= 5 else "B" if tdr < 10 else "C" if tdr < 20 else "D" if tdr < 50 else "E"
    print(f"LOC: {loc}")
    print(f"Issues (approx): {issues}")
    print(f"Estimated remediation: {rem_hours:.1f} h")
    print(f"Estimated development cost: {dev_hours:.1f} h")
    print(f"TDR: {tdr:.2f}%  → Rating {rating}")
    print("(A≤5% B<10% C<20% D<50% E≥50% — Sonar-style approximation)")


if __name__ == "__main__":
    main()
