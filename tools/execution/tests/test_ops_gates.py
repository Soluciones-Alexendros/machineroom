"""Puertas de ejecución: ops (argv, subproceso, handler), aprobación y preflight."""

from __future__ import annotations

import io
import sys
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from execution import approval, ops, preflight  # noqa: E402
from execution.registry import OpSpec  # noqa: E402

DIG = "d" * 64


def spec(**overrides: Any) -> OpSpec:
    base = OpSpec(operation_id="fake_op", effect="write-workspace", skill="fake", require_approval=False, timeout=5)
    return replace(base, **overrides)


def ctx(op_spec: OpSpec, params: dict[str, Any] | None = None) -> Any:
    return ops._ExecContext(
        operation_id=op_spec.operation_id,
        target=".",
        params=params or {},
        spec=op_spec,
        digest=DIG,
        handler_id="",
    )


@pytest.fixture
def fake_operation(monkeypatch: pytest.MonkeyPatch) -> Callable[..., OpSpec]:
    """Serve one fake operation through ops.get_operation with no handler."""

    def install(op_spec: OpSpec, handler: Any = None) -> OpSpec:
        monkeypatch.setattr(ops, "get_operation", lambda operation_id: op_spec)
        monkeypatch.setattr(ops, "get_handler", lambda operation_id: handler)
        return op_spec

    return install


# --- ops: subprocess executor ---


def test_subprocess_success_and_failure_detail() -> None:
    ok = ops._run_subprocess("op", ["true"], "read", timeout=5, cwd=None, run_id="r", digest=DIG)
    failed = ops._run_subprocess(
        "op", [sys.executable, "-c", "import sys; sys.stderr.write('boom'); sys.exit(3)"], "read",
        timeout=5, cwd=None, run_id="r", digest=DIG,
    )  # fmt: skip

    assert (ok.outcome, ok.returncode, ok.run_id, ok.plan_digest) == ("succeeded", 0, "r", DIG)
    assert (failed.outcome, failed.returncode, failed.detail) == ("failed", 3, "boom")


def test_subprocess_reads_input_and_cwd(tmp_path: Path) -> None:
    code = "import os, sys; print(sys.stdin.read(), os.getcwd(), file=sys.stderr); sys.exit(1)"

    res = ops._run_subprocess(
        "op", [sys.executable, "-c", code], "read", timeout=5, cwd=str(tmp_path), run_id="r", digest=DIG,
        input_data="hello",
    )  # fmt: skip

    assert res.detail.strip() == f"hello {tmp_path}"


def test_subprocess_timeout_kills_the_group_and_is_cancelled() -> None:
    res = ops._run_subprocess("op", ["sleep", "30"], "read", timeout=1, cwd=None, run_id="r", digest=DIG)

    assert (res.outcome, res.returncode) == ("cancelled", 124)
    assert "reconciliation_required" in res.detail
    assert res.duration_ms < 10_000


def test_subprocess_missing_binary_is_127() -> None:
    res = ops._run_subprocess("op", ["/nonexistent/bin"], "read", timeout=5, cwd=None, run_id="r", digest=DIG)

    assert (res.outcome, res.returncode) == ("failed", 127)


def test_execute_argv_without_argv_is_blocked() -> None:
    res = ops._execute_argv(ctx(spec()), argv=[], cwd=None, run_id="r")

    assert (res.outcome, res.detail) == ("blocked", "no handler and no argv_template")


# --- ops: run_registered through argv templates ---


def test_run_registered_runs_argv_template(fake_operation: Callable[..., OpSpec]) -> None:
    fake_operation(spec(argv_template=(sys.executable, "-c", "import sys; sys.exit(int(sys.argv[1]))", "{code}")))

    assert ops.run_registered("fake_op", {"code": "0"}).outcome == "succeeded"
    assert ops.run_registered("fake_op", {"code": "4"}).returncode == 4


@pytest.mark.parametrize("shell", ["bash", "/bin/sh", "dash", "zsh"])
@pytest.mark.parametrize("flag", ["-c", "-lc"])
def test_run_registered_rejects_shell_escape(fake_operation: Callable[..., OpSpec], shell: str, flag: str) -> None:
    fake_operation(spec(argv_template=(shell, flag, "{cmd}")))

    res = ops.run_registered("fake_op", {"cmd": "echo hi"})

    assert (res.outcome, res.returncode, res.detail) == ("blocked", 2, "shell -c escape rejected")


def test_shell_without_c_flag_is_not_an_escape() -> None:
    assert ops._reject_shell_escape(["bash", "script.sh"]) is None
    assert ops._reject_shell_escape(["bash"]) is None
    assert ops._reject_shell_escape([]) is None


def test_run_registered_requires_snapshot_when_declared(fake_operation: Callable[..., OpSpec]) -> None:
    fake_operation(spec(require_snapshot=True, argv_template=("true",)))

    assert ops.run_registered("fake_op").detail == "snapshot_id required"
    assert ops.run_registered("fake_op", {"snapshot_id": "s1"}).outcome == "succeeded"


def test_run_registered_drops_insufficient_approval_token(fake_operation: Callable[..., OpSpec]) -> None:
    seen: dict[str, Any] = {}

    def handler(params: dict[str, Any]) -> int:
        seen.update(params)
        return 0

    fake_operation(spec(), handler)

    assert ops.run_registered("fake_op", {"approved": "yes", "x": 1}).outcome == "succeeded"
    assert seen == {"x": 1}


def test_run_registered_blocks_when_handler_changes_after_approval(
    fake_operation: Callable[..., OpSpec], monkeypatch: pytest.MonkeyPatch
) -> None:
    handlers = iter([lambda params: 0, lambda params: 0])
    fake_operation(spec())
    monkeypatch.setattr(ops, "get_handler", lambda operation_id: next(handlers))

    res = ops.run_registered("fake_op")

    assert (res.outcome, res.detail) == ("blocked", "handler identity changed between approval and execution")


def test_mutating_effect_needs_approval_even_without_flag(fake_operation: Callable[..., OpSpec]) -> None:
    fake_operation(spec(effect="mutate-host", argv_template=("true",)))

    res = ops.run_registered("fake_op", {"snapshot_id": "s"})

    assert res.outcome == "blocked"
    assert "no trusted approval provider" in res.detail


def test_approval_for_another_digest_is_rejected(
    fake_operation: Callable[..., OpSpec], monkeypatch: pytest.MonkeyPatch
) -> None:
    class WrongDigest(approval.ApprovalProvider):
        def decide(self, request: approval.ApprovalRequest) -> approval.ApprovalDecision:
            return approval.ApprovalDecision(True, "stale approval", "test", "0" * 64)

    fake_operation(spec(require_approval=True, argv_template=("true",)))
    monkeypatch.setattr(ops, "provider_from_env", WrongDigest)

    assert ops.run_registered("fake_op").detail == "stale approval"


# --- ops: handler results ---


@pytest.mark.parametrize(
    ("returned", "outcome", "code"),
    [(0, "succeeded", 0), (5, "failed", 5), (None, "blocked", None)],
)
def test_handler_return_values(returned: Any, outcome: str, code: int | None) -> None:
    res = ops._invoke_handler(ctx(spec()), lambda params: returned, start=0.0, run_id="r")

    assert (res.outcome, res.returncode, res.run_id, res.plan_digest) == (outcome, code, "r", DIG)


def test_handler_exception_is_failed_with_truncated_detail() -> None:
    def boom(params: dict[str, Any]) -> int:
        raise RuntimeError("x" * 900)

    res = ops._invoke_handler(ctx(spec()), boom, start=0.0, run_id="r")

    assert (res.outcome, res.returncode, len(res.detail)) == ("failed", 1, 500)


def test_handler_opresult_inherits_run_id_and_digest() -> None:
    inner = ops.OpResult("fake_op", "succeeded", 0, 1, "", "read")

    res = ops._invoke_handler(ctx(spec()), lambda params: inner, start=0.0, run_id="r")

    assert (res.run_id, res.plan_digest) == ("r", DIG)


def test_handler_identity_is_qualified_and_empty_for_none() -> None:
    def handler() -> None:
        return None

    assert ops._handler_identity(None) == ""
    assert ops._handler_identity(handler).startswith(
        f"{__name__}.test_handler_identity_is_qualified_and_empty_for_none"
    )


def test_free_form_fence_rejects_policy_kwargs_and_delegates_otherwise(fake_operation: Callable[..., OpSpec]) -> None:
    fake_operation(spec(), lambda params: 0)

    assert ops.reject_free_form_run(operation_id="fake_op", effect="read").outcome == "blocked"
    assert ops.reject_free_form_run(operation_id="fake_op", require_approval=False).effect == "unknown"
    assert ops.reject_free_form_run(operation_id="fake_op").outcome == "succeeded"


# --- verify_and_store / run_verified preconditions ---


@pytest.mark.parametrize(
    ("kwargs", "message"),
    [
        ({"plan_id": " "}, "plan_id and task_id required"),
        ({"artifacts": []}, "artifacts required for verified evidence"),
        ({"skill": "role-back"}, "does not match operation skill"),
    ],
)
def test_verify_and_store_preconditions(tmp_path: Path, kwargs: dict[str, Any], message: str) -> None:
    params: dict[str, Any] = {
        "repo": tmp_path,
        "input_digest": DIG,
        "phase": "INTEGRATE",
        "skill": "project-status",
        "target": "repo",
        "plan_id": "p",
        "task_id": "t",
        "artifacts": ["a.txt"],
        "verifier": lambda result, root: [],
    }
    params.update(kwargs)

    with pytest.raises(ValueError, match=message):
        ops.verify_and_store(ops.OpResult("integrate", "succeeded", 0, 1, "", "write-workspace"), **params)


@pytest.mark.parametrize(
    ("kwargs", "message"),
    [
        ({"verifier": None}, "verifier required before execution"),
        ({"task_id": ""}, "plan_id and task_id required"),
        ({"artifacts": []}, "artifacts required before execution"),
        ({"skill": "role-back"}, "does not match operation skill"),
        ({"repo": Path("/nonexistent/repo")}, "repo is not a directory"),
    ],
)
def test_run_verified_preconditions(tmp_path: Path, kwargs: dict[str, Any], message: str) -> None:
    params: dict[str, Any] = {
        "repo": tmp_path,
        "phase": "INTEGRATE",
        "skill": "project-status",
        "target": "repo",
        "plan_id": "p",
        "task_id": "t",
        "artifacts": ["a.txt"],
        "verifier": lambda result, root: [],
    }
    params.update(kwargs)

    with pytest.raises(ValueError, match=message):
        ops.run_verified("integrate", **params)


def test_verifier_exception_turns_success_into_failed_evidence(tmp_path: Path) -> None:
    (tmp_path / "a.txt").write_text("a", encoding="utf-8")

    def broken(result: ops.OpResult, root: Path) -> list[dict[str, Any]]:
        raise RuntimeError("cannot read")

    verified = ops.verify_and_store(
        ops.OpResult("integrate", "succeeded", 0, 1, "", "write-workspace", run_id="", plan_digest=DIG),
        repo=tmp_path, input_digest=DIG, phase="INTEGRATE", skill="project-status", target="repo",
        plan_id="p", task_id="t", artifacts=["a.txt"], verifier=broken,
    )  # fmt: skip

    assert verified.outcome == "failed"
    assert verified.result.detail == "verifier error: RuntimeError: cannot read"


# --- approval ---


def request() -> approval.ApprovalRequest:
    return approval.ApprovalRequest("fake_op", ".", {"a": 1}, ("mutate-host",), DIG, effects_detail="skill=x")


def test_base_provider_is_abstract() -> None:
    with pytest.raises(NotImplementedError):
        approval.ApprovalProvider().decide(request())


def test_interactive_provider_refuses_without_tty(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(approval, "sys_stdin_isatty", lambda: False)

    decision = approval.InteractiveProvider().decide(request())

    assert (decision.allowed, decision.reason) == (False, "non-interactive; cannot prompt")


@pytest.mark.parametrize(
    ("typed", "allowed", "reason"),
    [
        ("fake_op\n", True, "operator typed operation id"),
        ("yes\n", False, "mismatched confirmation"),
        ("", False, "EOF"),
    ],
)
def test_interactive_provider_confirmation(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], typed: str, allowed: bool, reason: str
) -> None:
    monkeypatch.setattr(approval, "sys_stdin_isatty", lambda: True)
    monkeypatch.setattr(sys, "stdin", io.StringIO(typed))

    decision = approval.InteractiveProvider().decide(request())

    assert (decision.allowed, decision.reason, decision.covers_digest) == (allowed, reason, DIG)
    assert "APPROVAL REQUIRED" in capsys.readouterr().out


def test_sys_stdin_isatty_reflects_stdin(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))

    assert approval.sys_stdin_isatty() is False


@pytest.mark.parametrize(
    ("mode", "provider"),
    [("interactive", approval.InteractiveProvider), ("deny", approval.DenyProvider), ("other", approval.DenyProvider)],
)
def test_provider_from_env(monkeypatch: pytest.MonkeyPatch, mode: str, provider: type) -> None:
    # The legacy-prefix fallback itself is covered in test_env_legacy.py.
    monkeypatch.setattr(approval, "env_with_legacy", lambda name, default="": mode)

    assert type(approval.provider_from_env()) is provider


# --- preflight ---


def skill_tree(root: Path, skill: str = "fake") -> Path:
    (root / ".git").mkdir(parents=True)
    (root / "skills" / skill).mkdir(parents=True)
    (root / "skills" / skill / "SKILL.md").write_text("---\nname: fake\n---\n", encoding="utf-8")
    return root


def test_workspace_root_found_by_git_or_router(tmp_path: Path) -> None:
    by_git = skill_tree(tmp_path / "a")
    by_router = tmp_path / "b"
    (by_router / "skills").mkdir(parents=True)
    (by_router / "tools/workspace-router").mkdir(parents=True)
    (by_git / "skills/fake/deep").mkdir()

    assert preflight.resolve_workspace_root(by_git / "skills/fake/deep") == by_git.resolve()
    assert preflight.resolve_workspace_root(by_router) == by_router.resolve()
    assert preflight.resolve_workspace_root(tmp_path) is None


def test_skill_root_resolution(tmp_path: Path) -> None:
    root = skill_tree(tmp_path)

    assert preflight.resolve_skill_root("fake", root) == (root / "skills/fake").resolve()
    assert preflight.resolve_skill_root("absent", root) is None
    assert preflight.resolve_skill_root("fake", skill_root=root / "skills/fake") == (root / "skills/fake").resolve()
    assert preflight.resolve_skill_root("fake", skill_root=root) is None


def test_skill_root_without_workspace_is_none(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.chdir(tmp_path)

    assert preflight.resolve_skill_root("fake") is None


def test_check_binaries_reports_required_and_optional() -> None:
    res = preflight.check_binaries(["sh", "definitely-missing-bin"], ["also-missing-bin", "sh"])

    assert res.ok is False
    assert res.blocked_reasons == ["missing required binary: definitely-missing-bin"]
    assert res.optional_missing == ["also-missing-bin"]


def test_shared_dependencies_lookup(tmp_path: Path) -> None:
    root = skill_tree(tmp_path)
    (root / "skills/fake/vendor/execution").mkdir(parents=True)

    assert preflight.check_shared_dependencies(root / "skills/fake", ["tools/execution", "tools/missing"]) == [
        "tools/missing"
    ]


def contract(**overrides: Any) -> dict[str, Any]:
    data: dict[str, Any] = {"skill": "fake", "distribution": "standalone"}
    data.update(overrides)
    return data


def test_preflight_workspace_required_outside_workspace_is_blocked(tmp_path: Path) -> None:
    res = preflight.preflight_contract(contract(distribution="workspace-required"), cwd=tmp_path)

    assert res.ok is False
    assert "workspace-required skill" in res.blocked_reasons[0]


def test_preflight_unknown_skill_is_blocked(tmp_path: Path) -> None:
    res = preflight.preflight_contract(contract(skill="absent"), cwd=skill_tree(tmp_path))

    assert res.blocked_reasons == ["skill root not found for absent"]


def test_preflight_collects_every_blocking_reason(tmp_path: Path) -> None:
    root = skill_tree(tmp_path)
    data = contract(
        shared_dependencies=["tools/nowhere"],
        system_requirements={
            "binaries": ["definitely-missing-bin"],
            "optional_binaries": ["opt-missing"],
            "network": True,
        },
    )

    res = preflight.preflight_contract(data, cwd=root, allow_network=False)

    assert res.ok is False
    assert res.skill_root == str((root / "skills/fake").resolve())
    assert res.workspace_root == str(root.resolve())
    assert res.blocked_reasons[0].startswith("standalone missing shared_dependencies: ['tools/nowhere']")
    assert res.blocked_reasons[1:] == [
        "missing required binary: definitely-missing-bin",
        "network:required-but-not-authorized",
    ]
    assert res.optional_missing == ["opt-missing"]


def test_preflight_network_allowed_by_env(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("MACHINEROOM_ALLOW_NETWORK", "1")

    res = preflight.preflight_contract(contract(system_requirements={"network": True}), cwd=skill_tree(tmp_path))

    assert (res.ok, res.blocked_reasons) == (True, [])
