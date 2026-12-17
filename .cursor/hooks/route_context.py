#!/usr/bin/env python3
"""sessionStart hook: deterministic skill routing from the request and repo state.

The router is the native ``mr route --context`` engine. This hook is only a
thin adapter that never blocks the session: when the binary or the catalog is
unavailable it reports that no match was produced instead of guessing.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

# Hooks run from the installed runtime, whose files are digest-verified: never
# write __pycache__ next to them.
sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]


def candidate_binaries() -> list[Path]:
    candidates = [ROOT / "bin" / "mr", ROOT / "runtime/target/release/mr"]
    home = os.environ.get("HOME")
    if home:
        candidates.append(Path(home) / ".machineroom" / "bin" / "mr")
    found = shutil.which("mr")
    if found:
        candidates.append(Path(found))
    return candidates


def mr_binary() -> str | None:
    for candidate in candidate_binaries():
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return None


def read_payload() -> dict[str, object]:
    if sys.stdin.isatty():
        return {}
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, OSError):
        return {}
    return payload if isinstance(payload, dict) else {}


def route(text: str, binary: str) -> dict[str, object] | None:
    command = [binary, "route", "--context", "--json", "--top", "3"]
    if text:
        command.insert(2, text)
    try:
        process = subprocess.run(command, capture_output=True, text=True, timeout=10, check=False)
    except (OSError, subprocess.SubprocessError):
        return None
    if not process.stdout:
        return None
    try:
        report = json.loads(process.stdout)
    except json.JSONDecodeError:
        return None
    return report if isinstance(report, dict) else None


def main() -> int:
    payload = read_payload()
    text = str(payload.get("prompt") or payload.get("message") or "")
    binary = mr_binary()
    report = route(text, binary) if binary else None
    names = []
    if report is not None:
        for row in report.get("results", []):
            if isinstance(row, dict) and isinstance(row.get("name"), str):
                names.append(row["name"])
    if names:
        context = "Context routing (deterministic, not probabilistic): " + ", ".join(names)
    else:
        context = "Context routing: no catalog match; do not auto-select a skill."
    json.dump({"additional_context": context}, sys.stdout, ensure_ascii=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
