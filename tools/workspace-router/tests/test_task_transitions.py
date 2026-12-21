"""Task state machine: allowed moves, refused moves and the hand-off to the Rust worker."""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Any

import pytest

ROUTER = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROUTER))
sys.path.insert(0, str(ROUTER.parent))

import plan_runtime  # noqa: E402
import status_io  # noqa: E402
import task_lifecycle as tasks  # noqa: E402
from phase_advance import _assert_phase_transition, _bump_semver, advance_status  # noqa: E402
from status_bump import load_status, status_path  # noqa: E402

FIXTURE = ROUTER.parents[1] / "scripts/tests/fixtures/plans/minimal.md"
TASK = "fixture-read"
STATES = (
    "pending",
    "ready",
    "running",
    "awaiting_agent",
    "awaiting_approval",
    "succeeded",
    "failed",
    "blocked",
    "cancelled",
)
ACTIVE = {"running", "awaiting_agent", "awaiting_approval"}
MOVES: dict[str, tuple[Any, set[str], str]] = {
    "start": (tasks.start_task, {"pending", "ready"}, "running"),
    "await": (tasks.await_task, {"running"}, "awaiting_agent"),
    "fail": (lambda root, task: tasks.fail_task(root, task, detail="d" * 600), ACTIVE, "failed"),
    "block": (lambda root, task: tasks.block_task(root, task, detail="d" * 600), ACTIVE, "blocked"),
    "cancel": (lambda root, task: tasks.cancel_task(root, task, detail="d" * 600), ACTIVE, "cancelled"),
    "retry": (tasks.retry_task, {"failed", "blocked", "cancelled"}, "ready"),
}


@pytest.fixture
def root(tmp_path: Path) -> Path:
    plan = tmp_path / "plan.md"
    plan.write_text(FIXTURE.read_text(encoding="utf-8"), encoding="utf-8")
    tasks.activate_plan(tmp_path, "plan.md")
    return tmp_path


def force(root: Path, state: str) -> None:
    def change(data: dict[str, Any]) -> dict[str, Any]:
        data["tasks"][TASK]["state"] = state
        return data

    status_io._with_status_lock(root, change)


@pytest.mark.parametrize("state", STATES)
@pytest.mark.parametrize("move", MOVES)
def test_moves_are_allowed_only_from_their_states(root: Path, move: str, state: str) -> None:
    action, allowed, target = MOVES[move]
    force(root, state)
    before = status_path(root).read_bytes()
    if state not in allowed:
        with pytest.raises(ValueError, match=TASK):
            action(root, TASK)
        assert status_path(root).read_bytes() == before
        return
    revision = load_status(root)["state_revision"]
    action(root, TASK)
    status = load_status(root)
    assert status["tasks"][TASK]["state"] == target
    assert status["state_revision"] == revision + 1
    assert len(status["tasks"][TASK].get("detail", "")) in (0, 500)


def test_unknown_names_are_refused(root: Path) -> None:
    with pytest.raises(ValueError, match="unknown task"):
        tasks.start_task(root, "other")
    with pytest.raises(ValueError, match="invalid awaiting state"):
        tasks.await_task(root, TASK, state="sleeping")
    status = load_status(root)
    status["tasks"] = {}
    status_io._atomic_write_yaml(status_path(root), status)
    with pytest.raises(ValueError, match="not initialized"):
        tasks.ready_tasks(root)


def test_only_one_plan_inside_the_repository(root: Path, tmp_path_factory: pytest.TempPathFactory) -> None:
    before = status_path(root).read_bytes()
    tasks.activate_plan(root, root / "plan.md")
    assert status_path(root).read_bytes() == before
    other = root / "other.md"
    other.write_text((root / "plan.md").read_text(encoding="utf-8"), encoding="utf-8")
    with pytest.raises(ValueError, match="another active plan"):
        tasks.activate_plan(root, other)
    outside = tmp_path_factory.mktemp("outside") / "plan.md"
    outside.write_text(other.read_text(encoding="utf-8"), encoding="utf-8")
    (root / "link.md").symlink_to(outside)
    for path in (outside, "../plan.md", "link.md"):
        with pytest.raises(ValueError, match="outside repo"):
            tasks.activate_plan(root, path)
    with pytest.raises(ValueError, match="not a file"):
        tasks.activate_plan(root, "none.md")


def test_rust_worker_receives_each_decision(root: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    calls: list[tuple[str, dict[str, Any]]] = []

    def call(operation: str, **fields: Any) -> Any:
        calls.append((operation, fields))
        return {**fields["status"], "marker": operation}

    monkeypatch.setattr(plan_runtime, "enabled", lambda: True)
    monkeypatch.setattr(plan_runtime, "call", call)
    for action, _allowed, target in MOVES.values():
        calls.clear()
        assert action(root, TASK)["marker"] == "transition"
        # The decision and the durable write both belong to the worker.
        assert [name for name, _ in calls] == ["transition", "persist_status"]
        assert calls[0][1]["state"] == target
        assert calls[0][1]["task"]["id"] == TASK
        assert calls[1][1]["pass_fds"] == (calls[1][1]["directory_fd"], calls[1][1]["lock_fd"])
    calls.clear()
    assert tasks.activate_plan(root, "plan.md")["marker"] == "activate"
    assert calls[0][1]["plan"]["path"] == "plan.md"
    assert "marker" not in load_status(root)


def test_phase_graph_only_moves_forward() -> None:
    _assert_phase_transition("DEFINE", "DEFINE")
    _assert_phase_transition("DEFINE", "SCHEMAS")
    _assert_phase_transition("STATUS", "DEFINE", allow_restart=True)
    for current, target, message in (
        ("STATUS", "DEFINE", "regress"),
        ("VALIDATE", "DEFINE", "regress"),
        ("DEFINE", "STATUS", "next allowed is SCHEMAS"),
        ("LATER", "DEFINE", "unknown phase"),
    ):
        with pytest.raises(ValueError, match=message):
            _assert_phase_transition(current, target)
    assert [_bump_semver("1.2.3", kind) for kind in ("major", "minor", "patch")] == ["2.0.0", "1.3.0", "1.2.4"]
    assert _bump_semver("1", "patch") == "1.0.1"


def test_awaiting_preview_does_not_write(root: Path) -> None:
    before = status_path(root).read_bytes()
    preview = advance_status(root, phase="DEFINE", allow_awaiting=True, write=False)
    assert preview["awaiting_phase"] == "DEFINE"
    assert status_path(root).read_bytes() == before
    with pytest.raises(ValueError, match="unknown phase"):
        advance_status(root, phase="LATER")
