"""Migrate plan operations through the installed Rust worker."""

from __future__ import annotations

import json
import os
import subprocess
from typing import Any


def worker() -> str | None:
    if os.environ.get("MR_CORE") == "py":
        return None
    return os.environ.get("MR_PLAN_CORE") or None


def enabled() -> bool:
    return worker() is not None


def call(operation: str, *, pass_fds: tuple[int, ...] = (), **fields: Any) -> Any:
    result = subprocess.run(
        [os.environ["MR_PLAN_CORE"], "__plan-worker"],
        input=json.dumps({"operation": operation, **fields}),
        text=True,
        capture_output=True,
        check=False,
        pass_fds=pass_fds,
        timeout=120,
    )
    if result.returncode:
        raise ValueError(result.stderr.strip() or f"Rust plan worker failed: {operation}")
    return json.loads(result.stdout)
