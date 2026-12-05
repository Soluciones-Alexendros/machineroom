"""Detached worktree, binary patch and staging integration tests."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]

sys.path.insert(0, str(ROOT / "tools"))

from orchestrator.worktrees import RunWorkspace, WorktreeManager, _clean_git_env  # noqa: E402


def _isolated_repo(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    subprocess.run(
        ["git", "clone", "--dissociate", f"file://{ROOT}", str(repo)],
        check=True,
        capture_output=True,
        env=_clean_git_env(),
    )
    subprocess.run(
        ["git", "config", "commit.gpgsign", "false"],
        cwd=repo,
        check=True,
        capture_output=True,
    )
    return repo


def _head(repo: Path) -> str:
    return subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=repo,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()


def _task(scope: list[str]) -> dict[str, Any]:
    return {"id": "writer", "write_scope": scope}


def test_untracked_patch_applies_to_staging_without_commit(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    manager = WorktreeManager(repo, _head(repo), temp_root=tmp_path / "worktrees")
    try:
        writer = manager.create("writer")
        (writer / "fixture-orchestration.txt").write_text("integrated\n", encoding="utf-8")
        patch, manifest = manager.capture_patch(writer, _task(["fixture-orchestration.txt"]))
        assert manifest["files"] == ["fixture-orchestration.txt"]
        staging = manager.create("staging")
        manager.apply_patch(staging, patch)
        assert (staging / "fixture-orchestration.txt").read_text(encoding="utf-8") == "integrated\n"
        assert subprocess.run(
            ["git", "rev-parse", "HEAD"],
            check=False,
            cwd=repo,
            capture_output=True,
            text=True,
        ).stdout.strip() == _head(repo)
    finally:
        manager.cleanup()


def test_binary_untracked_patch_preserves_bytes(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    manager = WorktreeManager(repo, _head(repo), temp_root=tmp_path / "worktrees")
    payload = bytes(range(256))
    try:
        writer = manager.create("writer")
        (writer / "fixture.bin").write_bytes(payload)
        patch, _manifest = manager.capture_patch(writer, _task(["fixture.bin"]))
        staging = manager.create("staging")
        manager.apply_patch(staging, patch)
        assert (staging / "fixture.bin").read_bytes() == payload
    finally:
        manager.cleanup()


def test_tracked_patch_records_updated_and_deleted_artifacts(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    manager = WorktreeManager(repo, _head(repo), temp_root=tmp_path / "worktrees")
    try:
        writer = manager.create("writer")
        (writer / "README.md").write_text("revised\n", encoding="utf-8")
        (writer / "LICENSE").unlink()
        patch, manifest = manager.capture_patch(writer, _task(["README.md", "LICENSE"]))
        assert manifest["files"] == ["LICENSE", "README.md"]
        assert manifest["sha256"]["LICENSE"] == "deleted"
        staging = manager.create("staging")
        manager.apply_patch(staging, patch, manifest=manifest)
        assert (staging / "README.md").read_text(encoding="utf-8") == "revised\n"
        assert not (staging / "LICENSE").exists()
        assert (repo / "LICENSE").is_file()
    finally:
        manager.cleanup()


def test_write_scope_violation_is_rejected(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    manager = WorktreeManager(repo, _head(repo), temp_root=tmp_path / "worktrees")
    try:
        writer = manager.create("writer")
        (writer / "README.md").write_text("out of scope\n", encoding="utf-8")
        with pytest.raises(ValueError, match="write_scope"):
            manager.capture_patch(writer, _task(["allowed.txt"]))
    finally:
        manager.cleanup()


def test_cleanup_only_removes_temporary_worktrees(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    root = tmp_path / "worktrees"
    manager = WorktreeManager(repo, _head(repo), temp_root=root)
    writer = manager.create("writer")
    (writer / "temporary.txt").write_text("disposable", encoding="utf-8")
    manager.cleanup()
    assert not root.exists()
    listed = subprocess.run(
        ["git", "worktree", "list", "--porcelain"],
        check=False,
        cwd=repo,
        capture_output=True,
        text=True,
    ).stdout
    assert str(writer) not in listed


def test_writer_seals_previous_patches_and_accepts_a_net_empty_base(tmp_path: Path) -> None:
    repo = _isolated_repo(tmp_path)
    base = _head(repo)
    workspace = RunWorkspace(repo, base, "test-orchestration", temp_root=tmp_path / "worktrees")
    filename = "reversible.bin"
    payload = bytes(range(256))
    try:
        first = workspace.create_writer("first")
        (first / filename).write_bytes(payload)
        patch, manifest = workspace.manager.capture_patch(first, {"id": "first", "write_scope": [filename]})
        workspace.integrate("first", patch, manifest)

        second = workspace.create_writer("second")
        assert (second / filename).read_bytes() == payload
        assert workspace.manager._changed_files(second) == []
        (second / filename).unlink()
        patch, manifest = workspace.manager.capture_patch(second, {"id": "second", "write_scope": [filename]})
        assert manifest["sha256"] == {filename: "deleted"}
        workspace.integrate("second", patch, manifest)

        with workspace.candidate("third") as candidate:
            assert _head(candidate) == base
            assert workspace.manager._changed_files(candidate) == []
            assert not (candidate / filename).exists()
        assert _head(repo) == base
    finally:
        workspace.cleanup()
