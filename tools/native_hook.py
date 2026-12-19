"""Resolve the native ``mr`` binary and invoke ``mr hook`` from Python tests."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import threading
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
_BUILD_LOCK = threading.Lock()


def _candidates(root: Path) -> list[Path]:
    found = [
        root / "bin" / "mr",
        root / "runtime" / "target" / "debug" / "mr",
        root / "runtime" / "target" / "release" / "mr",
    ]
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir:
        found.extend(
            [
                Path(target_dir) / "debug" / "mr",
                Path(target_dir) / "release" / "mr",
            ]
        )
    return found


def _existing(root: Path) -> Path | None:
    override = os.environ.get("MR_BIN")
    if override and Path(override).is_file():
        return Path(override)
    for candidate in _candidates(root):
        if candidate.is_file():
            return candidate
    return None


def _build_mr(root: Path) -> Path | None:
    manifest = root / "runtime" / "Cargo.toml"
    cargo = shutil.which("cargo")
    if not manifest.is_file() or cargo is None:
        return None
    subprocess.run(
        [cargo, "build", "--locked", "--quiet", "--manifest-path", str(manifest), "--bin", "mr"],
        cwd=root,
        check=True,
    )
    return _existing(root)


def mr_bin(root: Path = ROOT) -> Path:
    """Return the first existing ``mr`` candidate for ``root``.

    ``pipeline-python / test`` runs pytest without a prior ``cargo build``.
    When the checkout still has ``runtime/Cargo.toml`` and ``cargo`` is on
    ``PATH``, build the debug binary once instead of failing closed on a
    missing developer artifact.
    """
    found = _existing(root)
    if found is not None:
        return found
    with _BUILD_LOCK:
        found = _existing(root)
        if found is not None:
            return found
        built = _build_mr(root)
        if built is not None:
            return built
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
