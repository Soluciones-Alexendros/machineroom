"""Resolve the native ``mr`` binary and invoke ``mr hook`` from Python tests."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]


def mr_bin(root: Path = ROOT) -> Path:
    """Return the first existing ``mr`` candidate for ``root``."""
    override = os.environ.get("MR_BIN")
    if override and Path(override).is_file():
        return Path(override)
    candidates = [
        root / "bin" / "mr",
        root / "runtime" / "target" / "debug" / "mr",
        root / "runtime" / "target" / "release" / "mr",
    ]
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir:
        candidates.extend(
            [
                Path(target_dir) / "debug" / "mr",
                Path(target_dir) / "release" / "mr",
            ]
        )
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(f"native mr binary missing under {root}")


def run_hook(
    hook: str,
    protocol: str,
    stdin: str | bytes,
    *,
    root: Path = ROOT,
    binary: Path | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run ``mr hook`` with ``stdin`` and return the completed process."""
    payload = stdin.decode("utf-8") if isinstance(stdin, bytes) else stdin
    return subprocess.run(
        [str(binary or mr_bin(root)), "hook", hook, "--protocol", protocol],
        input=payload,
        capture_output=True,
        text=True,
        cwd=root,
        check=False,
    )


def cursor_gate(command: str, *, root: Path = ROOT) -> dict[str, Any]:
    """Return the Cursor shell-gate JSON for ``command``."""
    proc = run_hook(
        "shell-gate",
        "cursor",
        json.dumps({"command": command}),
        root=root,
    )
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip() or f"mr hook exited {proc.returncode}")
    payload = json.loads(proc.stdout)
    if not isinstance(payload, dict):
        raise RuntimeError("mr hook stdout is not a JSON object")
    return payload
