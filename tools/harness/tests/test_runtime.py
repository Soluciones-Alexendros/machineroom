"""Machine runtime sync and relative user-link helpers."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.cursor_install import (
    ConflictError,
    install_full,
    uninstall_full,
)
from harness.runtime import make_relative_symlink, sync_payload  # noqa: E402

USER_SCOPE_COMPONENTS = 25  # 18 skills + 3 agents + hooks.json + 3 hook scripts


def _assert_full_components(home: Path) -> None:
    """The doctor owns manifest validation; this checks the installed result."""
    manifest = home / ".cursor" / ".machineroom-full-manifest.json"
    data = json.loads(manifest.read_text(encoding="utf-8"))
    assert data["scope"] == "user"
    for item in data["resources"]:
        relative = item if isinstance(item, str) else item["path"]
        kind = "symlink" if isinstance(item, str) else item.get("kind", "symlink")
        path = manifest.parent / relative
        if kind == "generated":
            assert path.is_file() and not path.is_symlink(), relative
        else:
            assert path.is_symlink() and path.exists(), relative
            assert not Path(os.readlink(path)).is_absolute(), relative



def _runtime(home: Path) -> Path:
    dest = home / ".machineroom"
    sync_payload(ROOT, dest, origin="sync")
    return dest


def test_sync_payload_rejects_symlink_destination(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    dest = home / ".machineroom"
    dest.symlink_to(tmp_path / "elsewhere")
    with pytest.raises(ValueError, match="symlink"):
        sync_payload(ROOT, dest, origin="sync")


def test_sync_payload_copies_harness_payload(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    manifest = sync_payload(ROOT, home / ".machineroom", origin="sync")
    runtime = home / ".machineroom"
    assert runtime.is_dir() and not runtime.is_symlink()
    assert (runtime / "skills" / "project-status" / "SKILL.md").is_file()
    assert (runtime / ".cursor" / "agents" / "mr-verifier.md").is_file()
    assert (runtime / ".cursor" / "rules" / "machineroom.mdc").is_file()
    assert (runtime / "tools" / "execution" / "deny_list.py").is_file()
    assert (runtime / "extensions" / "machineroom" / "deny-list.json").is_file()
    assert not (runtime / "extensions" / "machineroom" / "index.ts").exists()
    assert manifest["origin"] == "sync"
    assert (runtime / ".runtime-manifest.json").is_file()


def test_runtime_shell_gate_decides_without_checkout_pythonpath(tmp_path: Path) -> None:
    """The installed hook must decide from the runtime copy, not the checkout."""
    home = tmp_path / "home"
    home.mkdir()
    runtime = _runtime(home)
    hook = runtime / ".cursor" / "hooks" / "shell_gate.py"
    env = os.environ.copy()
    env.pop("PYTHONPATH", None)
    env["PYTHONSAFEPATH"] = "1"
    proc = subprocess.run(
        [sys.executable, str(hook)],
        input=json.dumps({"command": "ssh host.example"}),
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert json.loads(proc.stdout)["permission"] == "deny"
    proc_path = subprocess.run(
        [sys.executable, str(hook)],
        input=json.dumps({"command": "echo ~/.ssh/config"}),
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )
    assert proc_path.returncode == 0, proc_path.stderr
    assert json.loads(proc_path.stdout)["permission"] != "deny"


def test_user_scope_relative_links_from_runtime(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    runtime = _runtime(home)
    target = home / ".cursor"
    result = install_full(ROOT, target, user_scope=True)
    assert result["scope"] == "user"
    assert result["installed"] == USER_SCOPE_COMPONENTS
    assert result["source_root"] == str(runtime.resolve())
    hooks = target / "hooks.json"
    assert hooks.is_symlink()
    assert not Path(os.readlink(hooks)).is_absolute()
    assert hooks.resolve() == (runtime / ".cursor" / "hooks.json").resolve()
    data = json.loads(hooks.read_text(encoding="utf-8"))
    commands = [entry["command"] for entries in data["hooks"].values() for entry in entries]
    assert commands and not any(".cursor/hooks/" in command for command in commands), commands
    skill = target / "skills" / "project-status"
    assert skill.is_symlink()
    assert not Path(os.readlink(skill)).is_absolute()
    assert skill.resolve() == (runtime / "skills" / "project-status").resolve()
    assert "Work/machineroom" not in os.readlink(skill)
    second = install_full(ROOT, target, user_scope=True)
    assert second["changed"] == 0
    assert second["skipped"] == USER_SCOPE_COMPONENTS
    _assert_full_components(home)
    uninstalled = uninstall_full(runtime, target)
    assert uninstalled["retained"] == []
    assert not hooks.exists()


def test_user_scope_requires_runtime(tmp_path: Path) -> None:
    home = tmp_path / "home"
    target = home / ".cursor"
    target.mkdir(parents=True)
    with pytest.raises(ValueError, match="runtime missing"):
        install_full(ROOT, target, user_scope=True)


def test_user_scope_preserves_foreign_hooks_file(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    _runtime(home)
    target = home / ".cursor"
    target.mkdir(parents=True)
    (target / "hooks.json").write_text('{"version": 1, "hooks": {}}', encoding="utf-8")
    with pytest.raises(ConflictError, match="real file/dir conflict"):
        install_full(ROOT, target, user_scope=True)
    assert (target / "hooks.json").read_text(encoding="utf-8") == '{"version": 1, "hooks": {}}'


def test_user_scope_migrates_prior_checkout_manifest(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    runtime = _runtime(home)
    target = home / ".cursor"
    # Simulate prior absolute install from the development checkout.
    target.mkdir(parents=True)
    (target / "skills").mkdir()
    old = target / "skills" / "project-status"
    old.symlink_to(ROOT / "skills" / "project-status")
    manifest = {
        "schema_version": 2,
        "source_root": str(ROOT),
        "components": "full",
        "scope": "user",
        "resources": [{"path": "skills/project-status", "kind": "symlink"}],
        "omitted": ["rules/machineroom.mdc"],
        "version": "7.1.2",
    }
    (target / ".machineroom-full-manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
    result = install_full(ROOT, target, user_scope=True)
    assert result["status"] == "ok"
    assert old.resolve() == (runtime / "skills" / "project-status").resolve()
    assert not Path(os.readlink(old)).is_absolute()


def test_relative_skill_links_pass_doctor(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    runtime = _runtime(home)
    skills = home / ".cursor" / "skills"
    skills.mkdir(parents=True)
    for skill in (runtime / "skills").iterdir():
        if skill.is_dir() and (skill / "SKILL.md").is_file():
            make_relative_symlink(skill, skills / skill.name)
    for skill in (runtime / "skills").iterdir():
        if skill.is_dir() and (skill / "SKILL.md").is_file():
            link = skills / skill.name
            assert link.is_symlink()
            assert not Path(os.readlink(link)).is_absolute()
            assert link.resolve() == skill.resolve()
