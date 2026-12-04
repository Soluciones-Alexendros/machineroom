"""Read-only skill discovery through Codex App Server."""

from __future__ import annotations

import json
import queue
import shutil
import subprocess
import threading
import time
from contextlib import suppress
from pathlib import Path
from typing import Any

from harness.base import Check
from harness.subprocess_run import kill_process_group


def _skills(binary: str, root: Path) -> list[dict[str, Any]]:
    messages: queue.Queue[str | None] = queue.Queue(maxsize=32)
    with subprocess.Popen(
        [binary, "app-server"],
        cwd=root,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        start_new_session=True,
    ) as process:
        assert process.stdin is not None and process.stdout is not None
        output = process.stdout
        stopped = threading.Event()

        def read() -> None:
            for line in output:
                try:
                    messages.put(line, timeout=1)
                except queue.Full:
                    return
                if stopped.is_set():
                    return
            with suppress(queue.Full):
                messages.put_nowait(None)

        reader = threading.Thread(target=read, daemon=True)
        reader.start()
        deadline = time.monotonic() + 15
        stdin = process.stdin

        def send(message: dict[str, Any]) -> None:
            stdin.write(json.dumps(message) + "\n")
            stdin.flush()

        def response(request_id: int) -> dict[str, Any]:
            while time.monotonic() < deadline:
                line = messages.get(timeout=max(0.01, deadline - time.monotonic()))
                if line is None:
                    raise ValueError("Codex App Server closed stdout")
                message = json.loads(line)
                if not isinstance(message, dict):
                    raise ValueError("invalid Codex App Server message")
                if message.get("id") != request_id:
                    continue
                if "error" in message or not isinstance(message.get("result"), dict):
                    raise ValueError("Codex App Server rejected the discovery request")
                result: dict[str, Any] = message["result"]
                return result
            raise TimeoutError("Codex App Server discovery timed out")

        try:
            send(
                {
                    "id": 1,
                    "method": "initialize",
                    "params": {"clientInfo": {"name": "machineroom_doctor", "title": "Machineroom", "version": "1"}},
                }
            )
            response(1)
            send({"method": "initialized", "params": {}})
            send({"id": 2, "method": "skills/list", "params": {"cwds": [str(root)], "forceReload": True}})
            rows = response(2).get("data", [])
            if not isinstance(rows, list):
                raise ValueError("invalid Codex skills/list data")
            for row in rows:
                if isinstance(row, dict) and row.get("cwd") == str(root):
                    skills = row.get("skills")
                    if not isinstance(skills, list) or not all(isinstance(item, dict) for item in skills):
                        raise ValueError("invalid Codex skills/list response")
                    return [dict(item) for item in skills]
            raise ValueError("Codex did not report the requested project")
        finally:
            stopped.set()
            kill_process_group(process)
            reader.join(timeout=2)


def codex_discovery_check(root: Path, expected: set[str]) -> Check:
    check = "codex-native-discovery"
    binary = shutil.which("codex")
    if binary is None:
        return Check(check, "B", "not_run", "codex binary not on PATH")
    try:
        items = _skills(binary, root.resolve())
    except (OSError, ValueError, queue.Empty) as error:
        return Check(check, "B", "blocked", f"Codex discovery unavailable: {error or type(error).__name__}")
    counts = dict.fromkeys(expected, 0)
    for item in items:
        name = item.get("name")
        if isinstance(name, str) and name in counts and item.get("enabled", True):
            counts[name] += 1
    missing = sorted(name for name, count in counts.items() if count == 0)
    duplicates = sorted(name for name, count in counts.items() if count > 1)
    if missing or duplicates:
        return Check(check, "B", "fail", f"missing={missing} duplicate={duplicates}")
    return Check(check, "B", "pass", f"{len(expected)} catalog skills discovered once")
