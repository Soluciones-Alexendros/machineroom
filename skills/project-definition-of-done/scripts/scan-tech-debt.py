#!/usr/bin/env python3
"""
Detect package roots and run (or inventory) tech-debt probes.

Outputs JSON to stdout. Never promotes skip / missing tool / not_run to PASS.

Usage:
  python3 scripts/scan-tech-debt.py [path] [--mode static|probe] [--budget N]
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path
from typing import Any

PROBE_STATUSES = frozenset({"ok", "zero", "not_installed", "failed", "stale", "not_run"})
SKIP_DIR_NAMES = frozenset({"node_modules", "target", "dist", ".git", ".venv", "venv", "__pycache__"})
TODO_RE = re.compile(r"TODO|FIXME|HACK|XXX", re.IGNORECASE)

MANIFEST_MARKERS: dict[str, tuple[str, ...]] = {
    "python": ("pyproject.toml", "setup.py", "requirements.txt", "Pipfile"),
    "node": ("package.json",),
    "rust": ("Cargo.toml",),
    "go": ("go.mod",),
    "java": ("pom.xml", "build.gradle", "build.gradle.kts"),
}

# Required probe ids per language for readiness gates (blocking when not_run).
REQUIRED_GATES: dict[str, tuple[str, ...]] = {
    "python": ("ruff",),
    "node": ("npm_audit",),
    "rust": ("cargo_clippy",),
    "go": ("golangci",),
    "java": (),
}


def probe_record(
    *,
    status: str,
    command: list[str] | None = None,
    scope: str = ".",
    coverage: str = "",
    code: int | None = None,
    stdout: str = "",
    stderr: str = "",
    error: str = "",
    issues: int | None = None,
) -> dict[str, Any]:
    if status not in PROBE_STATUSES:
        raise ValueError(f"invalid probe status: {status}")
    record: dict[str, Any] = {
        "status": status,
        "command": command or [],
        "scope": scope,
        "coverage": coverage or status,
    }
    if code is not None:
        record["code"] = code
    if stdout:
        record["stdout"] = stdout[:2000]
    if stderr:
        record["stderr"] = stderr[:500]
    if error:
        record["error"] = error
    if issues is not None:
        record["issues"] = issues
    return record


def should_skip_path(path: Path, root: Path) -> bool:
    try:
        rel_parts = path.relative_to(root).parts
    except ValueError:
        rel_parts = path.parts
    return any(part in SKIP_DIR_NAMES for part in rel_parts)


def inventory_package_roots(root: Path) -> dict[str, Any]:
    """Walk versioned manifests; exclude node_modules, target, .git, etc."""
    roots_by_lang: dict[str, list[str]] = {lang: [] for lang in MANIFEST_MARKERS}
    seen: set[tuple[str, str]] = set()

    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        if should_skip_path(path, root):
            continue
        name = path.name
        for lang, markers in MANIFEST_MARKERS.items():
            if name not in markers:
                continue
            pkg_dir = path.parent
            try:
                rel = str(pkg_dir.relative_to(root)) if pkg_dir != root else "."
            except ValueError:
                continue
            key = (lang, rel)
            if key in seen:
                continue
            seen.add(key)
            roots_by_lang[lang].append(rel)

    languages = [lang for lang, roots in roots_by_lang.items() if roots]
    return {
        "languages": languages or ["unknown"],
        "package_roots": {lang: roots for lang, roots in roots_by_lang.items() if roots},
    }


def run_command(
    argv: list[str],
    *,
    cwd: Path,
    timeout: int,
    budget: dict[str, int],
) -> dict[str, Any]:
    if budget["remaining"] <= 0:
        return probe_record(
            status="not_run",
            command=argv,
            scope=str(cwd),
            coverage="budget_exhausted",
            error="probe budget exhausted",
        )
    budget["remaining"] -= 1
    if shutil.which(argv[0]) is None:
        return probe_record(
            status="not_installed",
            command=argv,
            scope=str(cwd),
            coverage="tool_missing",
            error=f"{argv[0]} not on PATH",
        )
    try:
        completed = subprocess.run(
            argv,
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        return probe_record(
            status="failed",
            command=argv,
            scope=str(cwd),
            coverage="timeout",
            error=str(exc),
        )
    except OSError as exc:
        return probe_record(
            status="failed",
            command=argv,
            scope=str(cwd),
            coverage="os_error",
            error=str(exc),
        )

    stdout = completed.stdout or ""
    stderr = completed.stderr or ""
    if completed.returncode != 0:
        # Some linters exit non-zero when they find issues; treat as ok with findings.
        if stdout.strip() or stderr.strip():
            return probe_record(
                status="ok",
                command=argv,
                scope=str(cwd),
                coverage="completed_with_findings_or_errors",
                code=completed.returncode,
                stdout=stdout,
                stderr=stderr,
            )
        return probe_record(
            status="failed",
            command=argv,
            scope=str(cwd),
            coverage="nonzero_empty",
            code=completed.returncode,
            stdout=stdout,
            stderr=stderr,
        )
    if not stdout.strip() and not stderr.strip():
        return probe_record(
            status="zero",
            command=argv,
            scope=str(cwd),
            coverage="completed_empty",
            code=0,
        )
    return probe_record(
        status="ok",
        command=argv,
        scope=str(cwd),
        coverage="completed",
        code=0,
        stdout=stdout,
        stderr=stderr,
    )


def static_probe(tool: str, command: list[str], scope: str) -> dict[str, Any]:
    """Static mode: inventory only — never execute analyzers or npx --yes."""
    if shutil.which(command[0]) is None:
        return probe_record(
            status="not_installed",
            command=command,
            scope=scope,
            coverage="tool_missing",
            error=f"{command[0]} not on PATH",
        )
    return probe_record(
        status="not_run",
        command=command,
        scope=scope,
        coverage="static_mode",
        error=f"{tool} available but not executed in static mode",
    )


def hot_files(root: Path, mode: str, budget: dict[str, int]) -> dict[str, Any]:
    cmd = ["git", "log", "--pretty=format:", "--name-only"]
    if mode == "static":
        return static_probe("git_hot_files", cmd, str(root))
    result = run_command(cmd, cwd=root, timeout=60, budget=budget)
    if result["status"] not in {"ok", "zero"}:
        return result
    counts = Counter(line for line in (result.get("stdout") or "").splitlines() if line.strip())
    top = counts.most_common(15)
    stdout = "\n".join(f"{count:>7} {path}" for path, count in top)
    status = "zero" if not top else "ok"
    return probe_record(
        status=status,
        command=cmd,
        scope=str(root),
        coverage="git_churn",
        code=result.get("code"),
        stdout=stdout,
    )


def todo_count(root: Path) -> dict[str, Any]:
    matches: list[str] = []
    try:
        for path in root.rglob("*"):
            if not path.is_file() or should_skip_path(path, root):
                continue
            try:
                text = path.read_text(encoding="utf-8", errors="ignore")
            except OSError:
                continue
            count = len(TODO_RE.findall(text))
            if count:
                matches.append(f"{path.relative_to(root)}:{count}")
        status = "zero" if not matches else "ok"
        return probe_record(
            status=status,
            command=["todo_scan"],
            scope=str(root),
            coverage="todo_markers",
            code=0,
            stdout="\n".join(matches),
            issues=len(matches),
        )
    except OSError as exc:
        return probe_record(
            status="failed",
            command=["todo_scan"],
            scope=str(root),
            coverage="os_error",
            error=str(exc),
        )


def resolve_scope(root: Path, rel: str) -> Path:
    return root if rel == "." else root / rel


def add_language_probes(
    *,
    result: dict[str, Any],
    root: Path,
    inventory: dict[str, Any],
    mode: str,
    budget: dict[str, int],
    timeout: int,
) -> None:
    checks: dict[str, Any] = result["checks"]
    package_roots: dict[str, list[str]] = inventory.get("package_roots", {})

    def emit(name: str, command: list[str], scope_rel: str) -> None:
        scope_path = resolve_scope(root, scope_rel)
        if mode == "static":
            checks[name] = static_probe(name, command, scope_rel)
        else:
            checks[name] = run_command(command, cwd=scope_path, timeout=timeout, budget=budget)
            checks[name]["scope"] = scope_rel

    for scope_rel in package_roots.get("python", []):
        emit("ruff", ["ruff", "check", ".", "--output-format", "json"], scope_rel)
        emit("radon_cc", ["radon", "cc", "-a", "-s", "."], scope_rel)
        emit("pytest_cov", ["pytest", "--cov", "--cov-report=term-missing", "-q"], scope_rel)

    for scope_rel in package_roots.get("node", []):
        emit("npm_audit", ["npm", "audit", "--json"], scope_rel)
        emit("npm_outdated", ["npm", "outdated", "--json"], scope_rel)
        # Controlled probe: pinned local eslint only — never npx --yes.
        emit("eslint", ["eslint", ".", "--format", "json"], scope_rel)

    for scope_rel in package_roots.get("rust", []):
        emit("cargo_clippy", ["cargo", "clippy", "--", "-D", "warnings"], scope_rel)
        emit("cargo_audit", ["cargo", "audit"], scope_rel)

    for scope_rel in package_roots.get("go", []):
        emit("golangci", ["golangci-lint", "run", "--out-format", "json"], scope_rel)
        emit("govulncheck", ["govulncheck", "./..."], scope_rel)

    # Duplication: local jscpd binary only (no npx --yes in either mode).
    jscpd_cmd = ["jscpd", ".", "--silent", "--reporters", "json"]
    if mode == "static":
        checks["jscpd"] = static_probe("jscpd", jscpd_cmd, ".")
    else:
        checks["jscpd"] = run_command(jscpd_cmd, cwd=root, timeout=timeout, budget=budget)


def required_gate_ids(languages: list[str]) -> list[str]:
    gates: list[str] = []
    for lang in languages:
        gates.extend(REQUIRED_GATES.get(lang, ()))
    # Preserve order, unique.
    seen: set[str] = set()
    ordered: list[str] = []
    for gate in gates:
        if gate not in seen:
            seen.add(gate)
            ordered.append(gate)
    return ordered


def evaluate_readiness(scan: dict[str, Any]) -> dict[str, Any]:
    """Block readiness dictamen when a required gate is not_run (or missing)."""
    languages = scan.get("languages") or []
    checks = scan.get("checks") or {}
    required = required_gate_ids(languages)
    blockers: list[dict[str, str]] = []

    for gate in required:
        record = checks.get(gate)
        if record is None:
            blockers.append({"gate": gate, "status": "not_run", "reason": "required gate absent from checks"})
            continue
        status = record.get("status", "not_run")
        if status == "not_run":
            blockers.append(
                {
                    "gate": gate,
                    "status": status,
                    "reason": record.get("error") or record.get("coverage") or "required gate not executed",
                }
            )
        elif status == "not_installed":
            blockers.append(
                {
                    "gate": gate,
                    "status": status,
                    "reason": record.get("error") or "required tool not installed",
                }
            )

    if blockers:
        return {
            "dictamen": "blocked",
            "reason": "required_gates_incomplete",
            "required_gates": required,
            "blockers": blockers,
        }
    return {
        "dictamen": "probes_complete",
        "reason": "required_gates_executed",
        "required_gates": required,
        "blockers": [],
    }


def build_scan(root: Path, mode: str, budget_limit: int, timeout: int) -> dict[str, Any]:
    inventory = inventory_package_roots(root)
    budget = {"remaining": budget_limit}
    result: dict[str, Any] = {
        "root": str(root),
        "mode": mode,
        "languages": inventory["languages"],
        "package_roots": inventory["package_roots"],
        "checks": {},
        "budget": {"limit": budget_limit, "remaining": budget_limit},
    }

    if mode == "static":
        result["checks"]["git_status"] = static_probe("git_status", ["git", "status", "--porcelain"], ".")
    else:
        result["checks"]["git_status"] = run_command(
            ["git", "status", "--porcelain"],
            cwd=root,
            timeout=timeout,
            budget=budget,
        )

    result["checks"]["hot_files"] = hot_files(root, mode, budget)
    # Filesystem TODO scan is always safe and counts as a completed probe.
    result["checks"]["todo_count"] = todo_count(root)

    add_language_probes(
        result=result,
        root=root,
        inventory=inventory,
        mode=mode,
        budget=budget,
        timeout=timeout,
    )

    result["budget"]["remaining"] = budget["remaining"]
    result["coverage"] = {
        "tools_total": len(result["checks"]),
        "by_status": _count_statuses(result["checks"]),
        "valid_sources": [
            name
            for name, rec in result["checks"].items()
            if isinstance(rec, dict) and rec.get("status") in {"ok", "zero"}
        ],
    }
    result["readiness"] = evaluate_readiness(result)
    return result


def _count_statuses(checks: dict[str, Any]) -> dict[str, int]:
    counts = {status: 0 for status in sorted(PROBE_STATUSES)}
    for rec in checks.values():
        if isinstance(rec, dict):
            status = rec.get("status")
            if status in counts:
                counts[status] += 1
    return counts


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Tech-debt scan with explicit probe status vocabulary.")
    parser.add_argument("path", nargs="?", default=".", help="Repository root")
    parser.add_argument(
        "--mode",
        choices=("static", "probe"),
        default="static",
        help="static: inventory + tool presence only; probe: controlled execution (no npx --yes)",
    )
    parser.add_argument("--budget", type=int, default=20, help="Max subprocess probes in probe mode")
    parser.add_argument("--timeout", type=int, default=60, help="Per-command timeout seconds")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    root = Path(args.path).resolve()
    result = build_scan(root, mode=args.mode, budget_limit=args.budget, timeout=args.timeout)
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
