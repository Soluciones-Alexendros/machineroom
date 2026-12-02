#!/usr/bin/env python3
"""
Estimate a simple Technical Debt Ratio from linter issues and LOC.
Usage: python3 scripts/estimate-tdr.py [path]
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()


def count_loc() -> int:
    try:
        r = subprocess.run(
            "find . -type f \\( -name '*.py' -o -name '*.js' -o -name '*.ts' "
            "-o -name '*.go' -o -name '*.rs' -o -name '*.java' \\) "
            "-not -path '*/node_modules/*' -not -path '*/target/*' "
            "-not -path '*/dist/*' -not -path '*/.git/*' "
            "| xargs wc -l 2>/dev/null | tail -1",
            shell=True,
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        parts = r.stdout.strip().split()
        return int(parts[0]) if parts else 0
    except Exception:
        return 0


def count_issues() -> int:
    issues = 0
    for cmd in [
        "ruff check . --statistics 2>/dev/null | awk '{s+=$1} END {print s}'",
        "npx eslint . --format json 2>/dev/null | python3 -c "
        "'import sys,json; d=json.load(sys.stdin); "
        "print(sum(len(f[\"messages\"]) for f in d))' 2>/dev/null || echo 0",
    ]:
        try:
            r = subprocess.run(
                cmd,
                shell=True,
                cwd=ROOT,
                capture_output=True,
                text=True,
                timeout=45,
                check=False,
            )
            if r.stdout.strip().isdigit():
                issues += int(r.stdout.strip())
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
