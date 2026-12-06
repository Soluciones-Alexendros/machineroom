#!/usr/bin/env python3
"""
Estimate Technical Debt Ratio only from valid analyzer sources.

Never emits Rating A (or any rating) when analyzers are missing, skipped,
or not_run. Without valid sources the rating field is omitted / unrated.

Usage:
  python3 scripts/estimate-tdr.py [path] [--json]
  python3 scripts/estimate-tdr.py [path] --from-scan scan.json
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

SOURCE_SUFFIXES = {".py", ".js", ".ts", ".go", ".rs", ".java"}
SKIP_DIR_NAMES = frozenset({"node_modules", "target", "dist", ".git", ".venv", "venv", "__pycache__"})
VALID_SOURCE_STATUSES = frozenset({"ok", "zero"})


def count_loc(root: Path) -> int:
    total = 0
    for path in root.rglob("*"):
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
    return total


def _run(argv: list[str], cwd: Path, timeout: int = 45) -> dict[str, Any]:
    if shutil.which(argv[0]) is None:
        return {
            "status": "not_installed",
            "command": argv,
            "issues": 0,
            "error": f"{argv[0]} not on PATH",
        }
    try:
        completed = subprocess.run(
            argv,
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except (subprocess.TimeoutExpired, OSError) as exc:
        return {
            "status": "failed",
            "command": argv,
            "issues": 0,
            "error": str(exc),
        }

    stdout = completed.stdout or ""
    if completed.returncode != 0 and not stdout.strip():
        return {
            "status": "failed",
            "command": argv,
            "issues": 0,
            "code": completed.returncode,
            "error": "nonzero_empty",
        }
    return {
        "status": "ok" if stdout.strip() or completed.returncode == 0 else "zero",
        "command": argv,
        "stdout": stdout,
        "code": completed.returncode,
    }


def count_ruff_issues(stdout: str) -> int:
    issues = 0
    for line in stdout.splitlines():
        part = line.strip().split(None, 1)
        if part and part[0].isdigit():
            issues += int(part[0])
    return issues


def count_eslint_issues(stdout: str) -> int:
    if not stdout.strip():
        return 0
    try:
        data = json.loads(stdout)
    except json.JSONDecodeError:
        return 0
    if not isinstance(data, list):
        return 0
    return sum(len(f.get("messages", [])) for f in data if isinstance(f, dict))


def collect_sources(root: Path) -> list[dict[str, Any]]:
    """Run local analyzers only (no npx). Record explicit status per tool."""
    sources: list[dict[str, Any]] = []

    ruff = _run(["ruff", "check", ".", "--statistics"], cwd=root)
    if ruff["status"] in VALID_SOURCE_STATUSES:
        issues = count_ruff_issues(ruff.get("stdout", ""))
        ruff["issues"] = issues
        if issues == 0 and ruff["status"] == "ok" and not (ruff.get("stdout") or "").strip():
            ruff["status"] = "zero"
    sources.append({**ruff, "tool": "ruff"})

    # Local eslint only — never npx --yes.
    eslint = _run(["eslint", ".", "--format", "json"], cwd=root)
    if eslint["status"] in VALID_SOURCE_STATUSES:
        issues = count_eslint_issues(eslint.get("stdout", ""))
        eslint["issues"] = issues
        if issues == 0:
            eslint["status"] = "zero" if eslint.get("code", 0) == 0 else "ok"
    sources.append({**eslint, "tool": "eslint"})

    return sources


def sources_from_scan(scan: dict[str, Any]) -> list[dict[str, Any]]:
    """Derive TDR sources from a prior scan-tech-debt JSON result."""
    sources: list[dict[str, Any]] = []
    checks = scan.get("checks") or {}
    for name in ("ruff", "eslint"):
        rec = checks.get(name)
        if not isinstance(rec, dict):
            sources.append(
                {
                    "tool": name,
                    "status": "not_run",
                    "issues": 0,
                    "error": "absent from scan",
                }
            )
            continue
        status = rec.get("status", "not_run")
        issues = 0
        if status in VALID_SOURCE_STATUSES:
            stdout = rec.get("stdout") or ""
            if name == "ruff":
                issues = count_ruff_issues(stdout) if "--statistics" in " ".join(rec.get("command") or []) else (
                    len(json.loads(stdout)) if stdout.strip().startswith("[") else 0
                )
                if stdout.strip().startswith("["):
                    try:
                        data = json.loads(stdout)
                        issues = len(data) if isinstance(data, list) else issues
                    except json.JSONDecodeError:
                        issues = rec.get("issues") or 0
                elif not issues:
                    issues = rec.get("issues") or 0
            elif name == "eslint":
                issues = count_eslint_issues(stdout)
            if issues == 0 and status == "ok" and not stdout.strip():
                status = "zero"
        sources.append(
            {
                "tool": name,
                "status": status,
                "issues": issues if status in VALID_SOURCE_STATUSES else 0,
                "command": rec.get("command") or [],
                "error": rec.get("error") or "",
            }
        )
    return sources


def rating_for_tdr(tdr: float) -> str:
    if tdr <= 5:
        return "A"
    if tdr < 10:
        return "B"
    if tdr < 20:
        return "C"
    if tdr < 50:
        return "D"
    return "E"


def estimate(root: Path, sources: list[dict[str, Any]]) -> dict[str, Any]:
    loc = count_loc(root)
    valid = [s for s in sources if s.get("status") in VALID_SOURCE_STATUSES]
    by_status: dict[str, int] = {}
    for src in sources:
        status = str(src.get("status", "not_run"))
        by_status[status] = by_status.get(status, 0) + 1
    coverage: dict[str, Any] = {
        "sources_total": len(sources),
        "sources_valid": len(valid),
        "by_status": by_status,
    }

    result: dict[str, Any] = {
        "root": str(root),
        "loc": loc,
        "sources": sources,
        "coverage": coverage,
    }

    if not valid:
        result["issues"] = None
        result["tdr"] = None
        result["rating"] = None
        result["rated"] = False
        result["reason"] = "no_valid_analyzer_sources"
        return result

    issues = sum(int(s.get("issues") or 0) for s in valid)
    rem_hours = (issues * 8) / 60
    dev_hours = (loc * 30) / 60
    tdr = (rem_hours / dev_hours * 100) if dev_hours > 0 else 0.0
    result.update(
        {
            "issues": issues,
            "remediation_hours": round(rem_hours, 1),
            "development_hours": round(dev_hours, 1),
            "tdr": round(tdr, 2),
            "rating": rating_for_tdr(tdr),
            "rated": True,
            "reason": "estimated_from_valid_sources",
        }
    )
    return result


def format_text(result: dict[str, Any]) -> str:
    lines = [
        f"LOC: {result['loc']}",
        f"Valid analyzer sources: {result['coverage']['sources_valid']}/{result['coverage']['sources_total']}",
    ]
    for src in result["sources"]:
        detail = f"  - {src['tool']}: status={src['status']}"
        if src.get("status") in VALID_SOURCE_STATUSES:
            detail += f" issues={src.get('issues', 0)}"
        elif src.get("error"):
            detail += f" ({src['error']})"
        lines.append(detail)

    if not result.get("rated"):
        lines.append("Issues (approx): n/a")
        lines.append("TDR: n/a")
        lines.append("Rating: unrated — no valid analyzer sources (never promote missing/not_run to A)")
        lines.append(f"Reason: {result.get('reason')}")
        return "\n".join(lines)

    lines.append(f"Issues (approx): {result['issues']}")
    lines.append(f"Estimated remediation: {result['remediation_hours']:.1f} h")
    lines.append(f"Estimated development cost: {result['development_hours']:.1f} h")
    lines.append(f"TDR: {result['tdr']:.2f}%  → Rating {result['rating']}")
    lines.append("(A≤5% B<10% C<20% D<50% E≥50% — Sonar-style approximation; valid sources only)")
    return "\n".join(lines)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Estimate TDR only from valid analyzer sources.")
    parser.add_argument("path", nargs="?", default=".", help="Repository root")
    parser.add_argument("--json", action="store_true", help="Emit JSON instead of text")
    parser.add_argument("--from-scan", default="", help="Reuse checks from scan-tech-debt JSON file")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    root = Path(args.path).resolve()
    if args.from_scan:
        scan = json.loads(Path(args.from_scan).read_text(encoding="utf-8"))
        sources = sources_from_scan(scan)
    else:
        sources = collect_sources(root)
    result = estimate(root, sources)
    if args.json:
        print(json.dumps(result, indent=2))
    else:
        print(format_text(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
