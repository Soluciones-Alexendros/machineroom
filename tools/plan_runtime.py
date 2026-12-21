"""Migrate plan operations through the installed Rust worker."""

from __future__ import annotations

import json
import os
import re
import stat
import subprocess
from pathlib import Path
from typing import Any


def worker() -> str | None:
    if not enabled():
        return None
    path = Path(os.environ["MR_PLAN_CORE"])
    if not path.is_absolute():
        raise ValueError("the Rust plan worker must use an absolute path")
    if re.fullmatch(r"/proc/[1-9][0-9]*/exe", str(path)):
        # Production pins the running mr even if a runtime update removes its release.
        name = Path(path.readlink()).name.removesuffix(" (deleted)")
    else:
        # An explicit development installation can select its compiled mr directly.
        name = path.name
    if name != "mr" or not path.is_file() or not os.access(path, os.X_OK):
        raise ValueError("the Rust plan worker must be an executable mr binary")
    descriptor = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_CLOEXEC)
    try:
        if not stat.S_ISREG(os.fstat(descriptor).st_mode) or os.read(descriptor, 4) != b"\x7fELF":
            raise ValueError("the Rust plan worker must be an ELF binary")
    finally:
        os.close(descriptor)
    return str(path)


def enabled() -> bool:
    return bool(os.environ.get("MR_PLAN_CORE"))


def command(mode: str) -> list[str]:
    binary = worker()
    if binary is None:
        raise ValueError("the Rust plan worker is disabled")
    return [binary, mode]


def call(operation: str, *, pass_fds: tuple[int, ...] = (), **fields: Any) -> Any:
    try:
        result = subprocess.run(
            command("__plan-worker"),
            input=json.dumps({"operation": operation, **fields}),
            text=True,
            capture_output=True,
            check=False,
            pass_fds=pass_fds,
            timeout=120,
        )
    except subprocess.TimeoutExpired as exc:
        raise ValueError(f"Rust plan worker timed out: {operation}") from exc
    if result.returncode:
        raise ValueError(result.stderr.strip() or f"Rust plan worker failed: {operation}")
    return json.loads(result.stdout)
