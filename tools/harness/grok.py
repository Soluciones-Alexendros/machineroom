"""Grok Build subagent adapter (Cursor-compatible layout, Grok CLI flags)."""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import time
import uuid
from pathlib import Path
from typing import Any

import plan_runtime
from execution.ops import OpResult
from execution.registry import get_operation
from orchestrator.model import RunContext
from orchestrator.ports import AdapterResult

from harness.base import Check
from harness.policy import assert_argv_policy, build_policy
from harness.subprocess_run import run_cancellable_subprocess


def resolve_grok_binary() -> str | None:
    return shutil.which("grok")


def grok_version(binary: str | None = None) -> str | None:
    binary = binary or resolve_grok_binary()
    if not binary:
        return None
    try:
        result = subprocess.run([binary, "--version"], capture_output=True, text=True, timeout=20, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return (result.stdout or result.stderr).strip() or None


def grok_discovery_check(root: Path, expected_skills: set[str]) -> Check:
    """Grok Build lists skills through ``grok inspect``; opt-in and read-only."""
    binary = resolve_grok_binary()
    if binary is None:
        return Check("grok-build-native-discovery", "B", "not_run", "grok binary missing")
    try:
        proc = subprocess.run(
            [binary, "inspect", "--json"],
            cwd=str(root),
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        return Check("grok-build-native-discovery", "B", "not_run", f"grok inspect failed: {exc}")
    if proc.returncode != 0:
        return Check("grok-build-native-discovery", "B", "not_run", f"grok inspect exited {proc.returncode}")
    try:
        data = json.loads(proc.stdout)
        if not isinstance(data, dict) or not isinstance(data.get("skills"), list):
            raise ValueError("invalid skill inventory")
        discovered = {str(item["name"]) for item in data["skills"] if isinstance(item, dict) and "name" in item}
    except (ValueError, TypeError, KeyError):
        return Check("grok-build-native-discovery", "B", "not_run", "grok inspect JSON not understood")
    missing = sorted(expected_skills - discovered)
    if missing and data.get("projectTrusted") is False:
        return Check("grok-build-native-discovery", "B", "blocked", "Grok Build does not trust this project")
    if missing:
        return Check("grok-build-native-discovery", "B", "fail", f"missing skills: {missing}")
    return Check("grok-build-native-discovery", "B", "pass", f"{len(expected_skills)} skills discovered")


class GrokSubagentAdapter:
    """Execute one task through the Grok Build CLI."""

    def __init__(
        self,
        *,
        binary: str | None = None,
        model: str | None = None,
        timeout: int = 300,
        credential_names: tuple[str, ...] = (),
    ) -> None:
        self.binary = binary or resolve_grok_binary() or "grok"
        self.model = model
        self.timeout = timeout
        self.credential_names = credential_names

    def execute(self, task: dict[str, Any], context: RunContext) -> AdapterResult:
        started = time.monotonic()
        run_id = str(uuid.uuid4())
        operation = get_operation(str(task["operation"]))
        packet = json.dumps({"task": task, "plan_id": context.plan_id, "run_id": context.run_id}, sort_keys=True)
        plan_digest = hashlib.sha256(packet.encode("utf-8")).hexdigest()
        policy = build_policy(
            harness="grok-build", task=task, timeout_s=self.timeout, credential_names=self.credential_names
        )
        prompt = f"Use skill {operation.skill}. Execute exactly this task packet and stop:\n{packet}\n"
        if policy.write_scope:
            prompt += "Write only these files under the workspace: " + ", ".join(policy.write_scope) + "\n"
            permission = "acceptEdits"
        else:
            prompt += "Read-only: do not create or modify files.\n"
            permission = "plan"
        argv = self._argv(context.repo, permission, prompt)
        run = run_cancellable_subprocess(
            argv,
            cwd=str(context.repo),
            env=policy.env_mapping(),
            timeout=self.timeout,
            cancel_event=context.cancel_event,
        )
        if run.timed_out:
            outcome = "cancelled"
            detail = "timeout; process group killed; reconciliation_required before retry"
        elif run.cancelled:
            outcome = "cancelled"
            detail = "cancelled"
        elif run.returncode != 0:
            outcome = "failed"
            detail = (run.stderr or run.stdout or "")[:500]
        else:
            outcome = "succeeded"
            detail = (run.stdout or run.stderr or "")[:500]
        operation_result = OpResult(
            operation.operation_id,
            outcome,
            124 if run.timed_out else run.returncode,
            int((time.monotonic() - started) * 1000),
            detail,
            operation.effect,
            run_id=run_id,
            plan_digest=plan_digest,
        )
        return AdapterResult(outcome, detail=detail, operation_result=operation_result)

    def _argv(self, repo: Path, permission: str, prompt: str) -> list[str]:
        argv = [self.binary, "-p", prompt, "--cwd", str(repo), "--permission-mode", permission]
        if self.model:
            argv.extend(["-m", self.model])
        argv.extend(["--sandbox", "enabled"])
        assert_argv_policy(argv)
        binary = Path(self.binary)
        if (core := plan_runtime.worker()) and binary.is_absolute() and binary.name == "grok":
            native = [core, "__grok-adapter", self.binary, str(repo), permission, prompt]
            if self.model:
                native.append(self.model)
            return native
        return argv
