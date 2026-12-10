"""Operator entry point, also runnable from a verified release outside its source tree."""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

from contracts.plan import load_plan, parse_plan, render_plan
from execution.ops import run_registered
from execution.registry import get_operation, register_handler
from operator_routines import HARNESS_BINARIES, ROUTINES, choices, words
from state_paths import state_dir

ROOT = Path(__file__).resolve().parents[1]


def call(relative: str, *args: str) -> int:
    interpreter = sys.executable if relative.endswith(".py") else "bash"
    return subprocess.call([interpreter, str(ROOT / relative), *args])


def diagnose(repo: Path, harness: str, *, native: bool = False) -> int:
    """Read-only health gate: native doctor when the release ships it.

    Pre-native fixture releases (bootstrap tests, older archives) fall back to
    the installer verification path instead of reimplementing diagnostics.
    """
    from harness.doctor import native_binary  # noqa: PLC0415  # shim resolver

    if native_binary() is not None:
        args = ["--target", str(repo), "--source", str(ROOT), "--harness", harness, "--json"]
        return call("tools/harness/doctor.py", *args, *(["--native"] if native else []))
    return call("tools/harness/installer_cli.py", "verify", "--harness", harness, "--repo", str(repo), "--json")


def plan(text: str, harness: str, routine: str, repo: Path) -> dict[str, Any]:
    op, skill, goal = ROUTINES[routine]
    spec = get_operation(op)
    selected: dict[str, Any] = {
        "version": 1,
        "intention": text,
        "repo": str(repo),
        "routine": routine,
        "harness": harness,
        "skill": skill,
        "operation": op,
        "effect": spec.effect,
        "approval_required": spec.require_approval,
        "acceptance": goal,
        "execution": "orchestrator" if routine == "preparar" else "local",
    }
    if routine == "preparar":
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()
        selected["tasks"] = change_tasks(text, revision)
        selected["effects"] = [
            "Crear estado y evidencias en .machineroom/",
            "Preparar un parche en un árbol de trabajo aislado",
        ]
    if routine == "diagnosticar":
        selected["install_command"] = [
            "machineroom",
            "install",
            "--harness",
            harness,
            "--repo",
            str(repo),
            "--version",
            "X.Y.Z",
        ]
    return selected


def change_tasks(text: str, revision: str) -> dict[str, Any]:
    key = hashlib.sha256((revision + text).encode()).hexdigest()[:16]
    return {
        "schema_version": 1,
        "plan_id": f"cambio-{key}",
        "base_revision": revision,
        "tasks": [
            {
                "id": "preparar-cambio",
                "phase": "DEFINE",
                "operation": "specify",
                "roles": [],
                "depends_on": [],
                "read_scope": ["README.md"],
                "write_scope": ["propuesta-de-cambio.md"],
                "artifacts": ["propuesta-de-cambio.md"],
                "acceptance": [
                    text,
                    "Write a Markdown proposal with a title, ## Alcance and ## Casos de prueba, each with substantive content.",
                ],
                "verification": ["proposal-review"],
                "on_failure": "stop",
            }
        ],
    }


def prepare(repo: Path, data: dict[str, Any], harness: str) -> int:
    # Orchestration adapters exist for Grok Build (and legacy Cursor). Codex and
    # OpenCode are installation targets; their model adapters are not wired yet.
    if harness not in {"grok-build"}:
        print(f"blocked: adaptador de orquestación no disponible para {harness}", file=sys.stderr)
        return 3
    if not shutil.which(HARNESS_BINARIES[harness]):
        print(f"blocked: binario de {harness} no disponible", file=sys.stderr)
        return 3
    state = state_dir(repo)
    path = state / "plans" / f"{data['plan_id']}.md"
    if path.resolve() != path or any(
        (state / name).is_symlink() for name in ("schemas", "status.yaml", "project.yaml")
    ):
        raise ValueError(f"ruta de estado enlazada: {state}")
    content = render_plan(data)
    if not all((state / name).is_file() for name in ("status.yaml", "project.yaml")):
        rc = call("tools/workspace-router/run.py", "--init", "--repo", str(repo))
        if rc:
            return rc
    runs = state / "runs"
    runs.mkdir(exist_ok=True)
    if runs.is_symlink():
        raise ValueError(f"ruta de ejecuciones enlazada: {runs}")
    fd = os.open(runs / ".operator.lock", os.O_RDWR | os.O_NONBLOCK | os.O_NOFOLLOW | os.O_CREAT, 0o600)
    with os.fdopen(fd, "r+") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("blocked: ya hay una ejecución del plan en este proyecto", file=sys.stderr)
            return 3
        path.parent.mkdir(parents=True, exist_ok=True)
        try:
            with path.open("x") as stream:
                stream.write(content)
        except FileExistsError:
            if path.read_text() != content and load_plan(path) != parse_plan(content):
                raise ValueError(f"plan existente distinto: {path}") from None
        return call(
            "tools/orchestrator/run.py", "--repo", str(repo), "--adapter", harness, "--plan", str(path), "--json"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description="Operar Machineroom desde un proyecto")
    subs = parser.add_subparsers(dest="command", required=True)
    for name in ("install", "doctor", "plan", "status"):
        sub = subs.add_parser(name)
        sub.add_argument("--repo", type=Path, default=Path.cwd())
        if name != "status":
            sub.add_argument("--harness", choices=HARNESS_BINARIES)
        if name == "install":
            sub.add_argument("--version", required=True)
        if name == "plan":
            sub.add_argument("intention")
            sub.add_argument("--out", type=Path, help="Guardar el plan para run")
        if name == "doctor":
            sub.add_argument("--native", action="store_true")
    subs.add_parser("run").add_argument("plan", type=Path)
    args = parser.parse_args()
    if args.command == "run":
        saved = json.load(sys.stdin) if args.plan == Path("-") else json.loads(args.plan.read_text())
        repo = Path(saved["repo"]).resolve()
        harness, text, routine = saved["harness"], saved["intention"], saved["routine"]
        if harness not in HARNESS_BINARIES or choices(text) != [routine] or saved != plan(text, harness, routine, repo):
            raise ValueError("el plan guardado o la revisión Git ha cambiado. Genera un plan nuevo.")
        if routine == "preparar":
            return prepare(repo, saved["tasks"], harness)
        op = ROUTINES[routine][0]

        def observe(_: dict[str, Any]) -> int:
            if routine == "auditar":
                return call("skills/project-status/scripts/audit-repo.sh", str(repo))
            return diagnose(repo, harness)

        register_handler(op, observe)
        result = run_registered(op, {}, target=str(repo), cwd=str(repo))
        if result.detail:
            print(result.detail, file=sys.stderr)
        return 0 if result.outcome == "succeeded" else (result.returncode or 1)
    repo = args.repo.resolve()
    if args.command == "status":
        return call("tools/workspace-router/run.py", "--status", "--repo", str(repo), "--json")
    if args.command == "plan":
        matches = choices(args.intention)
        if len(matches) != 1:
            print(json.dumps({"estado": "aclarar" if matches else "fuera_de_catalogo", "rutinas": matches}))
            return 3
        mentioned = words(args.intention).intersection(HARNESS_BINARIES)
        if not args.harness and len(mentioned) > 1:
            print("Aclara el agente con --harness.", file=sys.stderr)
            return 3
        harness = args.harness or next(iter(mentioned), "grok-build")
        saved = plan(args.intention, harness, matches[0], repo)
        content = json.dumps(saved, ensure_ascii=False, indent=2)
        if args.out:
            with args.out.open("x") as stream:
                stream.write(content + "\n")
        print(content)
        print(
            f"{harness}: binario {'disponible' if shutil.which(HARNESS_BINARIES[harness]) else 'ausente'}",
            file=sys.stderr,
        )
        return 0
    if args.command == "install":
        return call(
            "scripts/bootstrap.sh",
            "--version",
            args.version,
            "--harness",
            args.harness or "grok-build",
            "--target",
            str(repo),
        )
    # v11 shim: tools/harness/doctor.py delegates to native `mr doctor`.
    return diagnose(repo, args.harness or "all", native=args.native)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        raise SystemExit(2) from exc
