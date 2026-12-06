"""Invoke the reviewed task adapter on decisions from the native scheduler."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from concurrent.futures import FIRST_COMPLETED, Future, ThreadPoolExecutor, wait
from typing import Any

import plan_runtime

from orchestrator.model import RunSummary
from orchestrator.ports import AdapterResult


def run(
    tasks: tuple[dict[str, Any], ...],
    max_parallel: int,
    snapshot: Callable[[], dict[str, Any]],
    execute: Callable[[dict[str, Any]], AdapterResult],
) -> RunSummary:
    definitions = {str(task["id"]): task for task in tasks}
    active: dict[Future[AdapterResult], str] = {}
    results: list[AdapterResult] = []
    process = subprocess.Popen(
        plan_runtime.command("__plan-scheduler"),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        assert process.stdin is not None
        assert process.stdout is not None
        stream = process.stdin

        def send(value: object) -> None:
            stream.write(json.dumps(value) + "\n")
            stream.flush()

        send(
            {
                "tasks": [{key: task[key] for key in ("id", "depends_on", "on_failure")} for task in tasks],
                "max_parallel": max_parallel,
            }
        )
        with ThreadPoolExecutor(max_workers=max_parallel) as executor:
            for line in process.stdout:
                message = json.loads(line)
                event = message["event"]
                if event == "snapshot":
                    send(snapshot())
                elif event == "launch":
                    ids = message["ids"]
                    if (
                        not ids
                        or len(active) + len(ids) > max_parallel
                        or len(set(ids)) != len(ids)
                        or any(task_id not in definitions or task_id in active.values() for task_id in ids)
                    ):
                        raise ValueError("native scheduler returned an invalid admission")
                    for task_id in ids:
                        active[executor.submit(execute, definitions[task_id])] = task_id
                    send({"accepted": True})
                elif event == "wait":
                    if not active:
                        raise ValueError("native scheduler requested a wait without running tasks")
                    done, _ = wait(active, return_when=FIRST_COMPLETED)
                    completed = []
                    for future in done:
                        task_id = active.pop(future)
                        result = future.result()
                        results.append(result)
                        completed.append({"id": task_id, "outcome": result.outcome})
                    send(completed)
                elif event == "finished":
                    stream.close()
                    if (
                        active
                        or process.wait(timeout=5)
                        or message["outcome"]
                        not in {
                            "pass",
                            "failed",
                            "blocked",
                            "cancelled",
                        }
                    ):
                        raise ValueError("native scheduler returned an invalid final outcome")
                    return RunSummary(str(message["outcome"]), tuple(results))
                else:
                    raise ValueError(f"unknown native scheduler event: {event}")
        raise ValueError("native scheduler exited without a final outcome")
    finally:
        if process.poll() is None:
            process.kill()
        process.wait()
        if process.stdin is not None:
            process.stdin.close()
        if process.stdout is not None:
            process.stdout.close()
