"""Allowed verifier catalog — no arbitrary commands from plan Markdown/YAML."""

from __future__ import annotations

import shutil
import subprocess
import sys
import sysconfig
import tempfile
from collections.abc import Callable
from pathlib import Path
from typing import Any

from defusedxml.ElementTree import ParseError, parse
from execution.ops import OpResult
from execution.registry import get_operation

Verifier = Callable[[OpResult, Path], list[dict[str, Any]]]

ALLOWED_VERIFIER_IDS = frozenset(
    {
        "proposal-review",
        "document-review",
        "pytest-harness-policy",
        "pytest-orchestrator",
        "native-gate-contract",
        "native-cursor-bc",
        "native-cursor-e2e",
        "native-pi-e2e",
        "release-fixture-gate",
        "canonical-local-gates",
        "canon-gates",
        "independent-plan-review",
        "release-public-evidence",
        "release-public-smoke",
        "independent-content-check",
        "staged-paths",
    }
)


def resolve_verifier_ids(task: dict[str, Any]) -> tuple[str, ...]:
    raw = list(task.get("verification") or [])
    if not raw:
        raise ValueError(f"task {task.get('id')}: verification list is empty")
    unknown = sorted({str(item) for item in raw} - ALLOWED_VERIFIER_IDS)
    if unknown:
        raise ValueError(f"task {task.get('id')}: unknown verification ids: {unknown}")
    return tuple(str(item) for item in raw)


COMMANDS = {
    "pytest-orchestrator": (sys.executable, "-m", "pytest", "-q", "tools/orchestrator/tests"),
    "pytest-harness-policy": (sys.executable, "-m", "pytest", "-q", "tools/harness/tests/test_policy.py"),
}


PROVES = {
    **dict.fromkeys(COMMANDS, ("gate_result",)),
    "proposal-review": ("spec_deliverable",),
    "staged-paths": ("staged_paths",),
}


def _sandbox_env() -> dict[str, str]:
    """Entorno mínimo para el sandbox: nunca expone el HOME ni credenciales del operador."""
    return {
        "HOME": "/home/test",
        "PATH": "/usr/bin:/bin",
        "PYTHONDONTWRITEBYTECODE": "1",
        "PYTHONPATH": sysconfig.get_path("purelib"),
    }


def _bwrap_args(sandbox: str, command: tuple[str, ...], snapshot: Path, reports: Path) -> list[str]:
    """Argumentos de bubblewrap: árbol del proyecto aislado y toolchain de solo lectura."""
    mounts = []
    for path in dict.fromkeys(map(Path, ["/usr", "/bin", "/lib", "/lib64", sys.base_prefix, sys.prefix])):
        if path.exists():
            mounts.extend(["--ro-bind", str(path), str(path)])
    args = [
        sandbox,
        "--die-with-parent",
        "--unshare-all",
        "--new-session",
        "--tmpfs",
        "/tmp",
        *mounts,
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--bind",
        str(snapshot),
        "/project",
        "--dir",
        "/home/test",
        "--chdir",
        "/project",
        "--",
        "/bin/sh",
        "-ec",
        'git init -q && git add -A && git -c user.email=test@local -c user.name=test commit -qm snapshot && exec "$@"',
        "verify",
        str(Path(command[0]).resolve()),
        "-P",
        *command[1:],
        "--junitxml=/reports/pytest.xml",
    ]
    pos = args.index("--chdir")
    args[pos:pos] = ["--bind", str(reports), "/reports"]
    return args


def _verdict(
    proc: subprocess.CompletedProcess[bytes], reports: Path, command: tuple[str, ...]
) -> tuple[bool, str, str]:
    unavailable = proc.stderr.startswith(b"bwrap:") or b"No module named pytest" in proc.stderr
    status = "not_run" if unavailable else ("pass" if proc.returncode == 0 else "fail")
    detail = f"{' '.join(command)}: exit {proc.returncode}"
    if unavailable:
        detail += " (sandbox or pytest unavailable)"
    if proc.returncode == 0:
        try:
            cases = parse(reports / "pytest.xml").findall(".//testcase")
        except (OSError, ParseError):
            return False, "fail", detail + ": missing or invalid pytest report"
        skipped = sum(case.find("skipped") is not None for case in cases)
        detail += f": {len(cases)} cases, {skipped} skipped"
        if not cases or skipped:
            return False, "not_run", detail
    if proc.returncode:
        detail += ": " + (proc.stderr or proc.stdout)[-500:].decode(errors="replace").strip()
    return proc.returncode == 0, status, detail


def _run_check(command: tuple[str, ...], staging: Path) -> tuple[bool, str, str]:
    # Candidate tests are executable input. Expose a private project snapshot and
    # the Python toolchain, never the operator home, credentials or Git worktrees.
    sandbox = shutil.which("bwrap")
    if not sandbox:
        return False, "not_run", "bubblewrap unavailable"
    with tempfile.TemporaryDirectory() as temp:
        snapshot = Path(temp) / "project"
        shutil.copytree(staging, snapshot, symlinks=True, ignore=shutil.ignore_patterns(".git", ".venv", "__pycache__"))
        reports = Path(temp) / "reports"
        reports.mkdir()
        args = _bwrap_args(sandbox, command, snapshot, reports)
        env = _sandbox_env()
        proc = subprocess.run(args, env=env, capture_output=True, timeout=600, check=False)
        return _verdict(proc, reports, command)


def _proposal_sections(path: Path) -> bool:
    sections = {}
    heading = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            heading = line[3:].strip().casefold()
        elif heading and line.strip():
            sections[heading] = True
    return {"alcance", "casos de prueba"} <= sections.keys()


def resolve(task: dict[str, Any]) -> Verifier:
    identifiers = resolve_verifier_ids(task)
    operation = get_operation(str(task["operation"]))

    def verify(result: OpResult, staging: Path) -> list[dict[str, Any]]:
        checks: list[dict[str, Any]] = []
        for identifier in identifiers:
            command = COMMANDS.get(identifier)
            if command:
                ok, status, detail = _run_check(command, staging)
                checks.append({"kind": identifier, "ok": ok, "status": status, "detail": detail})
                continue
            elif identifier in {"proposal-review", "staged-paths"}:
                paths = [staging / name for name in task["write_scope"]]
                ok = bool(paths) and all(path.is_file() and path.stat().st_size for path in paths)
                if identifier == "proposal-review":
                    ok = ok and all(
                        path.read_text(encoding="utf-8").lstrip().startswith("# ") and _proposal_sections(path)
                        for path in paths
                    )
                detail = "checked declared deliverable paths and document structure"
            else:
                checks.append(
                    {"kind": identifier, "ok": False, "status": "not_run", "detail": "no verifier implemented"}
                )
                continue
            checks.append({"kind": identifier, "ok": ok, "detail": detail})
        proved: set[str] = set()
        for check in checks:
            if check["ok"]:
                proved.update(PROVES.get(check["kind"], ()))
        if all(check["ok"] for check in checks):
            for kind in operation.required_verifications:
                checks.append({"kind": kind, "ok": kind in proved, "detail": ", ".join(identifiers)})
        return checks

    return verify
