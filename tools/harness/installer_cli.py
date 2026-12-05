#!/usr/bin/env python3
"""CLI for the unified Machineroom installer (runtime + three harnesses).

Usage examples::

    machineroom-install runtime install --version 10.0.0
    machineroom-install runtime update --latest
    machineroom-install harness install --harness grok-build --repo ~/Work/app
    machineroom-install harness install --harness codex --user
    machineroom-install diagnose --repo ~/Work/app
    machineroom-install repair --harness opencode --user
    machineroom-install verify --repo ~/Work/app

Exit codes: 0 pass, 1 failure/deviation, 2 usage, 3 blocked/not_run.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
from pathlib import Path

# Allow direct execution (``python tools/harness/installer_cli.py``) and the
# packaged wrapper to import the sibling ``harness`` package.
TOOLS = Path(__file__).resolve().parents[1]
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from harness.installer import (  # noqa: E402
    HARNESS_SPECS,
    Diagnostician,
    Harness,
    HarnessInstaller,
    ReleaseFetcher,
    Repairer,
    RuntimeManager,
    RuntimeSyncer,
    Scope,
    Verifier,
)
from harness.runtime import InstallFailure, format_failure  # noqa: E402

HARNESS_CHOICES = [harness.value for harness in Harness]


def _runtime(args: argparse.Namespace) -> RuntimeManager:
    override = Path(args.runtime).resolve() if getattr(args, "runtime", None) else None
    return RuntimeManager(override=override)


def _repo(args: argparse.Namespace) -> Path | None:
    value = getattr(args, "repo", None)
    return Path(value).resolve() if value else None


def _emit(result: object, *, as_json: bool) -> None:
    if as_json:
        print(json.dumps(result, ensure_ascii=False, indent=2))


def _summary(command: str, result: dict[str, object]) -> str:
    status = result.get("status") or result.get("outcome") or "ok"
    return f"{command}: {status}"


def cmd_runtime_install(args: argparse.Namespace) -> int:
    runtime = _runtime(args)
    fetcher = ReleaseFetcher()
    syncer = RuntimeSyncer(runtime, fetcher, dry_run=args.dry_run)
    source = Path(args.source).resolve() if args.source else None
    result = syncer.install(args.version, source=source)
    _emit(result, as_json=args.json)
    if not args.json:
        action = "simularía" if args.dry_run else "instaló"
        print(f"runtime: {action} v{result.get('version')} en {result.get('destination')}")
    return 0


def cmd_runtime_update(args: argparse.Namespace) -> int:
    if args.version and args.latest:
        print("ERROR: usa --version o --latest, no ambos", file=sys.stderr)
        return 2
    runtime = _runtime(args)
    fetcher = ReleaseFetcher()
    syncer = RuntimeSyncer(runtime, fetcher, dry_run=args.dry_run)
    result = syncer.update(args.version, allow_downgrade=args.allow_downgrade)
    _emit(result, as_json=args.json)
    if not args.json:
        print(f"runtime: {'simulado' if args.dry_run else 'actualizado'} a v{result.get('version')}")
    return 0


def cmd_runtime_rollback(args: argparse.Namespace) -> int:
    result = _runtime(args).rollback()
    _emit(result, as_json=args.json)
    if not args.json:
        print(f"runtime: restauró v{result['version']} en {result['path']}")
    return 0


def cmd_harness_install(args: argparse.Namespace) -> int:
    installer = HarnessInstaller(
        runtime=_runtime(args),
        harness=Harness(args.harness),
        repo=_repo(args) or Path.cwd(),
        scope=Scope.USER if args.user else Scope.PROJECT,
        dry_run=args.dry_run,
    )
    result = installer.install()
    _emit(result, as_json=args.json)
    if not args.json:
        print(
            f"{args.harness}: {result.get('changed')} cambios, "
            f"{result.get('skipped')} sin cambios en {result.get('target')}"
        )
    return 0


def cmd_harness_uninstall(args: argparse.Namespace) -> int:
    installer = HarnessInstaller(
        runtime=_runtime(args),
        harness=Harness(args.harness),
        repo=_repo(args) or Path.cwd(),
        scope=Scope.USER if args.user else Scope.PROJECT,
    )
    result = installer.uninstall()
    _emit(result, as_json=args.json)
    if not args.json:
        print(f"{args.harness}: retirado de {result.get('target')}")
    return 0


def cmd_diagnose(args: argparse.Namespace) -> int:
    report = Diagnostician(
        runtime=_runtime(args),
        fetcher=ReleaseFetcher(),
        repo=_repo(args),
        harness=Harness(args.harness) if args.harness else None,
        offline=args.offline,
    ).diagnose()
    _emit(report, as_json=args.json)
    if not args.json:
        runtime = report["runtime"]
        print(
            f"runtime: {runtime.get('status')} v{runtime.get('version')}"
            f" (última {runtime.get('latest_version') or 'desconocida'})"
        )
        for name, harness in report["harnesses"].items():
            scopes = ", ".join(f"{scope}={data.get('status')}" for scope, data in harness["scopes"].items())
            print(f"{name}: {scopes or 'sin scopes'} · binario={harness.get('binary') or 'ausente'}")
        for deviation in report["deviations"]:
            print(f"  desviación: {deviation}")
    return 0 if report["status"] == "ok" else 1


def cmd_repair(args: argparse.Namespace) -> int:
    repairer = Repairer(
        runtime=_runtime(args),
        fetcher=ReleaseFetcher(),
        repo=_repo(args),
        dry_run=args.dry_run,
    )
    result = repairer.repair(
        Harness(args.harness) if args.harness else None,
        source=Path(args.source).resolve() if args.source else None,
        allow_downgrade=args.allow_downgrade,
    )
    _emit(result, as_json=args.json)
    if not args.json:
        print(f"repair: {'simulado' if args.dry_run else 'aplicado'}")
    return 0


def cmd_verify(args: argparse.Namespace) -> int:
    report = Verifier(runtime=_runtime(args), repo=_repo(args)).verify(Harness(args.harness) if args.harness else None)
    _emit(report, as_json=args.json)
    if not args.json:
        print(f"verify: {report['outcome']}")
        for check in report["checks"]:
            print(f"  {check['id']}: {check['outcome']} — {check['detail']}")
    return 0 if report["outcome"] == "pass" else 1


def cmd_status(args: argparse.Namespace) -> int:
    runtime = _runtime(args)
    report = runtime.verify()
    report["binary"] = {harness.value: shutil.which(spec.binary) for harness, spec in HARNESS_SPECS.items()}
    _emit(report, as_json=args.json)
    if not args.json:
        print(f"runtime: {report['status']} v{report.get('version')} en {report['path']}")
        for name, binary in report["binary"].items():
            print(f"  {name}: {binary or 'ausente'}")
    return 0 if report["status"] == "ok" else 1


def _common(parser: argparse.ArgumentParser, *, repo: bool = False) -> None:
    parser.add_argument("--runtime", type=Path, help="Runtime path override (default: ~/.machineroom)")
    parser.add_argument("--json", action="store_true", help="Salida JSON")
    if repo:
        parser.add_argument("--repo", type=Path, help="Raíz del proyecto (project scope)")
        parser.add_argument("--user", action="store_true", help="Instalar en el directorio de usuario del harness")
    parser.add_argument("--harness", choices=HARNESS_CHOICES, help="Harness objetivo")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="machineroom-install", description="Instalador unificado de Machineroom")
    sub = parser.add_subparsers(dest="command", required=True)

    install = sub.add_parser("runtime-install", help="Instalar un release verificado en el runtime")
    install.add_argument("--version", required=True)
    install.add_argument("--source", type=Path, help="Origen local (desarrollo/pruebas) en vez de descargar")
    install.add_argument("--runtime", type=Path)
    install.add_argument("--dry-run", action="store_true")
    install.add_argument("--json", action="store_true")
    install.set_defaults(func=cmd_runtime_install)

    update = sub.add_parser("runtime-update", help="Actualizar el runtime a latest o a una versión")
    group = update.add_mutually_exclusive_group()
    group.add_argument("--version")
    group.add_argument("--latest", action="store_true")
    update.add_argument(
        "--allow-downgrade", action="store_true", help="Permitir sobrescribir una versión local superior"
    )
    update.add_argument("--runtime", type=Path)
    update.add_argument("--dry-run", action="store_true")
    update.add_argument("--json", action="store_true")
    update.set_defaults(func=cmd_runtime_update)

    rollback = sub.add_parser("runtime-rollback", help="Restaurar la versión anterior del runtime")
    rollback.add_argument("--runtime", type=Path)
    rollback.add_argument("--json", action="store_true")
    rollback.set_defaults(func=cmd_runtime_rollback)

    harness_install = sub.add_parser("harness-install", help="Instalar un harness desde el runtime")
    harness_install.add_argument("--harness", choices=HARNESS_CHOICES, required=True)
    harness_install.add_argument("--repo", type=Path)
    harness_install.add_argument("--user", action="store_true")
    harness_install.add_argument("--runtime", type=Path)
    harness_install.add_argument("--dry-run", action="store_true")
    harness_install.add_argument("--json", action="store_true")
    harness_install.set_defaults(func=cmd_harness_install)

    harness_uninstall = sub.add_parser("harness-uninstall", help="Retirar un harness (solo recursos propios)")
    harness_uninstall.add_argument("--harness", choices=HARNESS_CHOICES, required=True)
    harness_uninstall.add_argument("--repo", type=Path)
    harness_uninstall.add_argument("--user", action="store_true")
    harness_uninstall.add_argument("--runtime", type=Path)
    harness_uninstall.add_argument("--json", action="store_true")
    harness_uninstall.set_defaults(func=cmd_harness_uninstall)

    diagnose = sub.add_parser("diagnose", help="Comparar runtime y harnesses con GitHub")
    _common(diagnose, repo=True)
    diagnose.add_argument("--offline", action="store_true", help="No consultar GitHub")
    diagnose.set_defaults(func=cmd_diagnose)

    repair = sub.add_parser("repair", help="Reparar desviaciones reinstalando runtime/harness")
    _common(repair, repo=True)
    repair.add_argument("--version", help="Versión de runtime a reinstalar (default: latest)")
    repair.add_argument("--source", type=Path, help="Origen local release-shaped en vez de descargar")
    repair.add_argument(
        "--allow-downgrade", action="store_true", help="Permitir sobrescribir una versión local superior"
    )
    repair.add_argument("--dry-run", action="store_true")
    repair.set_defaults(func=cmd_repair)

    verify = sub.add_parser("verify", help="Verificar integridad post-instalación")
    _common(verify, repo=True)
    verify.set_defaults(func=cmd_verify)

    status = sub.add_parser("status", help="Estado del runtime y binarios de harness")
    status.add_argument("--runtime", type=Path)
    status.add_argument("--json", action="store_true")
    status.set_defaults(func=cmd_status)

    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        return int(args.func(args))
    except InstallFailure as exc:
        print(format_failure(exc.component, exc.function, exc.detail), file=sys.stderr)
        if getattr(args, "json", False):
            print(json.dumps({"status": "failed", "detail": exc.detail, "failures": [exc.to_dict()]}))
        return 1
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        if getattr(args, "json", False):
            print(json.dumps({"status": "error", "detail": str(exc)}))
        return 2


if __name__ == "__main__":
    os.environ.setdefault("PYTHONDONTWRITEBYTECODE", "1")
    raise SystemExit(main())
