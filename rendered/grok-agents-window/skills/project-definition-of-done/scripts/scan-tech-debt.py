#!/usr/bin/env python3
"""
Detect primary language and available tooling, then run a basic tech-debt scan.
Outputs JSON summary to stdout.
Usage: python3 scripts/scan-tech-debt.py [path]
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path
from typing import Any

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
TODO_RE = re.compile(r"TODO|FIXME|HACK|XXX", re.IGNORECASE)
SKIP_DIR_NAMES = {"node_modules", "target", "dist", ".git"}


def run(argv: list[str], cwd: Path | None = None, timeout: int = 60) -> dict[str, Any]:
    try:
        r = subprocess.run(
            argv,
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


def hot_files() -> dict[str, Any]:
    try:
        r = subprocess.run(
            ["git", "log", "--pretty=format:", "--name-only"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        counts = Counter(line for line in r.stdout.splitlines() if line.strip())
        top = counts.most_common(15)
        stdout = "\n".join(f"{count:>7} {path}" for path, count in top)
        return {
            "ok": r.returncode == 0,
            "code": r.returncode,
            "stdout": stdout[:2000],
            "stderr": r.stderr[:500],
        }
    except Exception as exc:
        return {"ok": False, "error": str(exc)}


def todo_count() -> dict[str, Any]:
    matches: list[str] = []
    try:
        for path in ROOT.rglob("*"):
            if not path.is_file():
                continue
            if any(part in SKIP_DIR_NAMES for part in path.parts):
                continue
            try:
                text = path.read_text(encoding="utf-8", errors="ignore")
            except OSError:
                continue
            count = len(TODO_RE.findall(text))
            if count:
                matches.append(f"{path.relative_to(ROOT)}:{count}")
        stdout = "\n".join(matches)
        return {"ok": True, "code": 0, "stdout": stdout[:2000], "stderr": ""}
    except Exception as exc:
        return {"ok": False, "error": str(exc)}


def main() -> None:
    result: dict[str, Any] = {"root": str(ROOT), "languages": detect(), "checks": {}}

    result["checks"]["git_status"] = run(["git", "status", "--porcelain"])
    result["checks"]["hot_files"] = hot_files()
    result["checks"]["todo_count"] = todo_count()

    langs = result["languages"]
    if "python" in langs:
        result["checks"]["ruff"] = run(["ruff", "check", ".", "--output-format", "json"])
        result["checks"]["radon_cc"] = run(["radon", "cc", "-a", "-s", "."])
        result["checks"]["pytest_cov"] = run(["pytest", "--cov", "--cov-report=term-missing", "-q"])
    if "node" in langs:
        result["checks"]["npm_audit"] = run(["npm", "audit", "--json"])
        result["checks"]["npm_outdated"] = run(["npm", "outdated", "--json"])
        result["checks"]["eslint"] = run(["npx", "eslint", ".", "--format", "json"])
    if "rust" in langs:
        result["checks"]["cargo_clippy"] = run(["cargo", "clippy", "--", "-D", "warnings"])
        result["checks"]["cargo_audit"] = run(["cargo", "audit"])
    if "go" in langs:
        result["checks"]["golangci"] = run(["golangci-lint", "run", "--out-format", "json"])
        result["checks"]["govulncheck"] = run(["govulncheck", "./..."])

    result["checks"]["jscpd"] = run(
        [
            "npx",
            "--yes",
            "jscpd",
            ".",
            "--silent",
            "--reporters",
            "json",
            "--output",
            "/tmp/jscpd.json",
        ]
    )

    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
