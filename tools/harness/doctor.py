#!/usr/bin/env python3
"""Deprecated entry point: delegate harness diagnostics to ``mr doctor``.

The unified implementation lives in ``runtime/src/doctor.rs``. This module only
translates the historical CLI so callers and CI that still reference the path
keep working during the v11 transition; it contains no diagnostic logic.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
_REPO_BINARIES = (
    "bin/mr",
    "runtime/target/x86_64-unknown-linux-musl/debug/mr",
    "runtime/target/debug/mr",
    "runtime/target/release/mr",
)


def _executable(path: str | Path) -> bool:
    candidate = Path(path)
    return candidate.is_file() and os.access(candidate, os.X_OK)


def native_binary() -> str | None:
    """Resolve the native binary without embedding package-manager knowledge."""
    for name in ("MR_BIN", "MR_TEST_RUST_BIN"):
        value = os.environ.get(name)
        if value and _executable(value):
            return value
    found = shutil.which("mr")
    if found:
        return found
    for relative in _REPO_BINARIES:
        candidate = ROOT / relative
        if _executable(candidate):
            return str(candidate)
    return None


def parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Machineroom harness doctor (delegates to mr doctor)")
    parser.add_argument("--harness", choices=("grok-build", "codex", "opencode", "all"), default="all")
    parser.add_argument("--target", type=Path, default=Path("."))
    parser.add_argument("--source", type=Path, help="Package/catalog source when it differs from target")
    parser.add_argument(
        "--full",
        action="store_true",
        help="Require the complete Cursor component manifest",
    )
    parser.add_argument("--expected-version")
    parser.add_argument(
        "--native",
        action="store_true",
        help="Run native discovery checks when available",
    )
    parser.add_argument(
        "--home",
        type=Path,
        help="Inject home for legacy-runtime-home (tests / explicit opt-in)",
    )
    parser.add_argument(
        "--check-home",
        action="store_true",
        help="Include legacy-runtime-home against real Path.home() (or --home)",
    )
    parser.add_argument("--json", action="store_true")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = parser().parse_args(argv)
    binary = native_binary()
    if binary is None:
        print(
            "ERROR: native mr binary not found; set MR_BIN or build runtime/",
            file=sys.stderr,
        )
        return 2
    command = [binary, "doctor", "--harness", args.harness, "--target", str(args.target)]
    if args.source is not None:
        command += ["--source", str(args.source)]
    if args.home is not None:
        command += ["--home", str(args.home)]
    if args.expected_version:
        command += ["--expected-version", args.expected_version]
    for enabled, flag in (
        (args.full, "--full"),
        (args.native, "--native"),
        (args.check_home, "--check-home"),
        (args.json, "--json"),
    ):
        if enabled:
            command.append(flag)
    return subprocess.call(command)


if __name__ == "__main__":
    raise SystemExit(main())
