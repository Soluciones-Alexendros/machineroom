"""Measure the Python hook baseline from an installed Machineroom runtime."""

from __future__ import annotations

import argparse
import json
import math
import os
import platform
import shutil
import subprocess
from pathlib import Path
from time import perf_counter_ns

WARMUP = 5
SHELL_COMMAND = "curl --version"


def measure(interpreter: str, hook: Path, payload: str, samples: int) -> tuple[float, dict[str, str]]:
    elapsed = []
    output = ""
    for iteration in range(WARMUP + samples):
        start = perf_counter_ns()
        result = subprocess.run(
            [interpreter, str(hook)],
            env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
            input=payload,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        duration = perf_counter_ns() - start
        if result.stderr:
            raise ValueError(f"{hook}: {result.stderr.strip()}")
        if output and result.stdout != output:
            raise ValueError(f"{hook}: hook output varies between samples")
        output = result.stdout
        if iteration >= WARMUP:
            elapsed.append(duration)
    elapsed.sort()
    return elapsed[math.ceil(0.95 * samples) - 1] / 1_000_000, json.loads(output)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument("--samples", type=int, default=100)
    args = parser.parse_args()
    if args.samples < 1:
        parser.error("--samples must be positive")
    runtime = args.runtime.resolve()
    manifest = json.loads((runtime / ".runtime-manifest.json").read_text(encoding="utf-8"))
    interpreter = shutil.which("python3")
    if interpreter is None:
        parser.error("python3 is required")
    hooks = runtime / ".cursor" / "hooks"
    shell_p95, decision = measure(
        interpreter, hooks / "shell_gate.py", json.dumps({"command": SHELL_COMMAND}), args.samples
    )
    if decision.get("permission") != "allow":
        raise ValueError(f"unexpected shell gate decision: {decision}")
    session_p95, session = measure(interpreter, hooks / "session_start.py", "", args.samples)
    report = {
        "target": "grok-build",
        "machine": platform.machine(),
        "kernel": platform.release(),
        "python": subprocess.check_output([interpreter, "--version"], text=True).strip(),
        "runtime_version": manifest["version"],
        "runtime_digest": manifest["digest"],
        "samples": args.samples,
        "warmup": WARMUP,
        "shell_gate_command": SHELL_COMMAND,
        "shell_gate_p95_ms": round(shell_p95, 3),
        "session_start_p95_ms": round(session_p95, 3),
        "session_context_utf8_bytes": len(session["additional_context"].encode()),
    }
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
