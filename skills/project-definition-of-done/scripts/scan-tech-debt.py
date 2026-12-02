#!/usr/bin/env python3
"""
Detect primary language and available tooling, then run a basic tech-debt scan.
Outputs JSON summary to stdout.
Usage: python3 scripts/scan-tech-debt.py [path]
"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()


def run(cmd: str, cwd: Path | None = None, timeout: int = 60) -> dict[str, Any]:
    try:
        r = subprocess.run(
            cmd,
            shell=True,
            cwd=cwd or ROOT,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        return {
            "ok": r.returncode == 0,
            "code": r.returncode,
            "stdout": r.stdout[:2000],
            "stderr": r.stderr[:500],
        }
    except Exception as exc:
        return {"ok": False, "error": str(exc)}


def detect() -> list[str]:
    markers = {
        "python": ["pyproject.toml", "setup.py", "requirements.txt", "Pipfile"],
        "node": ["package.json"],
        "rust": ["Cargo.toml"],
        "go": ["go.mod"],
        "java": ["pom.xml", "build.gradle", "build.gradle.kts"],
    }
    found: list[str] = []
    for lang, files in markers.items():
        if any((ROOT / name).exists() for name in files):
            found.append(lang)
    return found or ["unknown"]


def main() -> None:
    result: dict[str, Any] = {"root": str(ROOT), "languages": detect(), "checks": {}}

    result["checks"]["git_status"] = run("git status --porcelain")
    result["checks"]["hot_files"] = run(
        "git log --pretty=format: --name-only | sort | uniq -c | sort -nr | head -15"
    )
    result["checks"]["todo_count"] = run(
        "rg -i -c 'TODO|FIXME|HACK|XXX' --glob '!node_modules' --glob '!target' "
        "--glob '!dist' --glob '!.git' || true"
    )

    langs = result["languages"]
    if "python" in langs:
        result["checks"]["ruff"] = run("ruff check . --output-format json || true")
        result["checks"]["radon_cc"] = run("radon cc -a -s . || true")
        result["checks"]["pytest_cov"] = run("pytest --cov --cov-report=term-missing -q || true")
    if "node" in langs:
        result["checks"]["npm_audit"] = run("npm audit --json || true")
        result["checks"]["npm_outdated"] = run("npm outdated --json || true")
        result["checks"]["eslint"] = run("npx eslint . --format json || true")
    if "rust" in langs:
        result["checks"]["cargo_clippy"] = run("cargo clippy -- -D warnings || true")
        result["checks"]["cargo_audit"] = run("cargo audit || true")
    if "go" in langs:
        result["checks"]["golangci"] = run("golangci-lint run --out-format json || true")
        result["checks"]["govulncheck"] = run("govulncheck ./... || true")

    result["checks"]["jscpd"] = run(
        "npx --yes jscpd . --silent --reporters json --output /tmp/jscpd.json 2>/dev/null || true"
    )

    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
