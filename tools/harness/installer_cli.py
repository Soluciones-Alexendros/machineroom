#!/usr/bin/env python3
"""Deprecated CI compatibility shim for the retired Python installer.

The canonical path is ``mr install`` and the native adapters in
``runtime/src/harness/``. The ``distro-smoke`` workflow still invokes
``installer_cli.py runtime-install`` from a source checkout with no Rust
binary; this shim keeps that lane alive by delegating the runtime materialization
to ``harness.runtime.sync_payload``. It contains no harness installation logic.

M12 status (#171): the shim is **blocked**, not retired. `.github/workflows/ci.yml`
lines around the distro-smoke job call this path directly, and `.github/**` is
outside the M12 write scope. Removing the file would break that lane. The shim
disappears when the workflow builds or downloads ``mr`` before the smoke step.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parents[1]
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from harness.runtime import InstallFailure, format_failure, sync_payload  # noqa: E402


def runtime_install(args: argparse.Namespace) -> int:
    source = Path(args.source).resolve()
    runtime = Path(args.runtime).resolve()
    if args.dry_run:
        print(json.dumps({"status": "simulated", "version": args.version, "destination": str(runtime)}))
        return 0
    manifest = sync_payload(source, runtime, origin=f"release:{args.version}")
    print(json.dumps({"status": "ok", **manifest, "destination": str(runtime)}))
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="installer_cli.py", description="Deprecated runtime-install shim")
    sub = parser.add_subparsers(dest="command", required=True)
    install = sub.add_parser("runtime-install")
    install.add_argument("--version", required=True)
    install.add_argument("--source", type=Path, required=True)
    install.add_argument("--runtime", type=Path, required=True)
    install.add_argument("--dry-run", action="store_true")
    install.add_argument("--json", action="store_true")
    install.set_defaults(func=runtime_install)
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except InstallFailure as exc:
        print(format_failure(exc.component, exc.function, exc.detail), file=sys.stderr)
        print(json.dumps({"status": "failed", "detail": exc.detail, "failures": [exc.to_dict()]}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
