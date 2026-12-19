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
sys.path.insert(0, str(ROOT / "tools" / "validate"))

from harness.runtime import make_relative_symlink, sync_payload  # noqa: E402
from native_hook import mr_bin  # noqa: E402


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


def _mr_bin() -> Path:
    return mr_bin(ROOT)


def test_runtime_shell_gate_decides_without_checkout_pythonpath(tmp_path: Path) -> None:
    """The installed hook must decide from the runtime copy, not the checkout."""
    home = tmp_path / "home"
    home.mkdir()
    runtime = _runtime(home)
    env = os.environ.copy()
    env.pop("PYTHONPATH", None)
    proc = subprocess.run(
        [str(_mr_bin()), "hook", "shell-gate", "--protocol", "cursor"],
        input=json.dumps({"command": "ssh host.example"}),
        capture_output=True,
        text=True,
        env=env,
        cwd=runtime,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert json.loads(proc.stdout)["permission"] == "deny"
    proc_path = subprocess.run(
        [str(_mr_bin()), "hook", "shell-gate", "--protocol", "cursor"],
        input=json.dumps({"command": "echo ~/.ssh/config"}),
        capture_output=True,
        text=True,
        env=env,
        cwd=runtime,
        check=False,
    )
    assert proc_path.returncode == 0, proc_path.stderr
    assert json.loads(proc_path.stdout)["permission"] != "deny"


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
