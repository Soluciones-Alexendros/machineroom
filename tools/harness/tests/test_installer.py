"""Unified installer: runtime sync, harness links, diagnose, repair and verify."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.installer import (  # noqa: E402
    HARNESS_SPECS,
    Diagnostician,
    Harness,
    HarnessInstaller,
    ReleaseFetcher,
    Repairer,
    RuntimeManager,
    RuntimeSyncer,
    Scope,
    Verifier,
    absolute_hook_commands,
    catalog_skills,
    sync_runtime,
    user_target,
)


def _runtime(tmp_path: Path, version: str = "9.9.9") -> RuntimeManager:
    home = tmp_path / "home"
    home.mkdir(exist_ok=True)
    runtime = home / ".machineroom"
    sync_runtime(ROOT, runtime, origin=f"release:{version}")
    return RuntimeManager(override=runtime)


def _fetcher(tmp_path: Path) -> ReleaseFetcher:
    return ReleaseFetcher(work_dir=tmp_path / "release")


def test_sync_runtime_copies_the_shared_payload(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    assert manager.exists()
    assert manager.version() == json.loads((ROOT / "package.json").read_text())["version"]
    assert (manager.root / "skills" / "project-status" / "SKILL.md").is_file()
    assert (manager.root / ".cursor" / "agents" / "mr-verifier.md").is_file()
    assert (manager.root / ".cursor" / "hooks.json").is_file()
    assert manager.missing_payload() == []
    assert manager.digest_matches_manifest()


def test_runtime_hook_commands_are_absolute(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    data = json.loads((manager.root / ".cursor" / "hooks.json").read_text())
    commands = [entry["command"] for entries in data["hooks"].values() for entry in entries]
    assert commands
    assert all(command.startswith(f"python3 {manager.root}") for command in commands), commands


def test_sync_runtime_rejects_symlink_destination(tmp_path: Path) -> None:
    destination = tmp_path / "runtime"
    destination.symlink_to(tmp_path / "elsewhere")
    with pytest.raises(ValueError, match="symlink"):
        sync_runtime(ROOT, destination, origin="release:1.2.3")


def test_runtime_manager_reports_missing_payload(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    (manager.root / ".cursor" / "rules" / "machineroom.mdc").unlink()
    report = manager.verify()
    assert report["status"] == "fail"
    assert ".cursor/rules/machineroom.mdc" in report["missing"]


def test_codex_project_install_links_only_skills(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    repo.mkdir()
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    result = installer.install()
    assert result["status"] == "ok"
    target = repo / ".codex"
    skills = catalog_skills(manager.root)
    assert (target / "skills").is_dir()
    for name in skills:
        link = target / "skills" / name
        assert link.is_symlink()
        assert Path(os.readlink(link)).is_absolute()
        assert link.resolve() == (manager.root / "skills" / name).resolve()
    manifest = json.loads((target / ".machineroom-install-manifest.json").read_text())
    assert manifest["harness"] == "codex"
    assert manifest["scope"] == "project"
    second = installer.install()
    assert second["changed"] == 0
    assert second["skipped"] == len(skills)


def test_opencode_user_install_uses_relative_links(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    manager = _runtime(tmp_path)
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "home" / ".config"))
    installer = HarnessInstaller(
        manager,
        Harness.OPENCODE,
        scope=Scope.USER,
        home=tmp_path / "home",
    )
    result = installer.install()
    assert result["status"] == "ok"
    target = tmp_path / "home" / ".config" / "opencode"
    link = target / "skills" / "project-status"
    assert link.is_symlink()
    assert not Path(os.readlink(link)).is_absolute()
    assert link.resolve() == (manager.root / "skills" / "project-status").resolve()
    uninstalled = installer.uninstall()
    assert "project-status" in uninstalled["removed"]
    assert not link.exists()


def test_codex_install_preserves_foreign_directory(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    foreign = repo / ".codex" / "skills" / "project-status"
    foreign.mkdir(parents=True)
    (foreign / "SKILL.md").write_text("---\nname: project-status\n---\n", encoding="utf-8")
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    with pytest.raises(ValueError, match="conflict"):
        installer.install()
    assert (foreign / "SKILL.md").is_file()


def test_codex_install_refuses_foreign_symlink(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    foreign = tmp_path / "outside" / "project-status"
    foreign.mkdir(parents=True)
    (foreign / "SKILL.md").write_text("---\nname: project-status\n---\n", encoding="utf-8")
    link = repo / ".codex" / "skills" / "project-status"
    link.parent.mkdir(parents=True)
    link.symlink_to(foreign)
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    with pytest.raises(ValueError, match="foreign symlink"):
        installer.install()
    assert link.is_symlink()
    assert link.resolve() == foreign.resolve()


def test_grok_build_user_install_reuses_full_manifest(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    home = tmp_path / "home"
    installer = HarnessInstaller(manager, Harness.GROK_BUILD, scope=Scope.USER, home=home)
    result = installer.install()
    assert result["status"] == "ok"
    target = home / ".cursor"
    assert (target / "hooks.json").is_symlink()
    assert (target / "agents" / "mr-verifier.md").is_symlink()
    assert (target / "skills" / "project-status").is_symlink()
    manifest = json.loads((target / ".machineroom-full-manifest.json").read_text())
    assert manifest["scope"] == "user"
    assert manifest["source_root"] == str(manager.root)
    # The runtime is the single source: the user install must not mutate it.
    assert manager.digest_matches_manifest()


def test_diagnose_reports_healthy_install_and_deviations(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    manager = _runtime(tmp_path)
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "home" / ".config"))
    repo = tmp_path / "repo"
    repo.mkdir()
    HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT).install()
    report = Diagnostician(
        manager,
        _fetcher(tmp_path),
        repo=repo,
        harness=Harness.CODEX,
        offline=True,
        home=tmp_path / "home",
    ).diagnose()
    assert report["status"] == "ok"
    assert report["harnesses"]["codex"]["scopes"]["project"]["status"] == "ok"
    # Break one owned link: diagnose must flag the deviation.
    (repo / ".codex" / "skills" / "project-status").unlink()
    broken = Diagnostician(
        manager,
        _fetcher(tmp_path),
        repo=repo,
        harness=Harness.CODEX,
        offline=True,
        home=tmp_path / "home",
    ).diagnose()
    assert "codex:project" in broken["deviations"]


def test_repair_restores_broken_links(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    repo.mkdir()
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    installer.install()
    (repo / ".codex" / "skills" / "project-status").unlink()
    repaired = Repairer(manager, _fetcher(tmp_path), repo=repo).repair_harness(Harness.CODEX, Scope.PROJECT)
    assert repaired["scopes"]["project"]["status"] == "ok"
    verify = Verifier(manager, repo=repo, home=tmp_path / "home").verify(Harness.CODEX)
    assert verify["outcome"] == "pass", verify["checks"]


def test_repair_runtime_from_local_source(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    (manager.root / "skills" / "project-status" / "SKILL.md").unlink()
    result = Repairer(manager, _fetcher(tmp_path)).repair_runtime(source=ROOT)
    assert result["status"] == "ok"
    assert (manager.root / "skills" / "project-status" / "SKILL.md").is_file()
    assert manager.digest_matches_manifest()


def test_verify_fails_when_runtime_digest_drifts(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    target = manager.root / "skills" / "project-status" / "SKILL.md"
    target.write_text(target.read_text() + "\n<!-- drift -->\n", encoding="utf-8")
    report = Verifier(manager).verify()
    assert report["outcome"] == "fail"
    assert any(check["id"] == "runtime-digest" and check["outcome"] == "fail" for check in report["checks"])


def test_diagnose_does_not_flag_a_local_version_ahead_of_github(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)

    class _OlderRelease(ReleaseFetcher):
        def latest_version(self) -> str:
            return "1.0.0"

    report = Diagnostician(manager, _OlderRelease(work_dir=tmp_path / "rel"), offline=False).diagnose()
    assert report["runtime"]["ahead_of_latest"] is True
    assert report["runtime"]["update_available"] is False
    assert "runtime-version" not in " ".join(report["deviations"])


def test_update_latest_refuses_to_downgrade_a_newer_runtime(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)

    class _OlderRelease(ReleaseFetcher):
        def latest_version(self) -> str:
            return "1.0.0"

    syncer = RuntimeSyncer(manager, _OlderRelease(work_dir=tmp_path / "rel"))
    with pytest.raises(ValueError, match="newer than latest"):
        syncer.update()


def test_absolute_hook_commands_uses_final_path(tmp_path: Path) -> None:
    runtime = tmp_path / "staging"
    (runtime / ".cursor").mkdir(parents=True)
    payload = {
        "hooks": {
            "sessionStart": [{"command": "python3 .cursor/hooks/session_start.py"}],
            "beforeShellExecution": [{"command": "python3 hooks/shell_gate.py"}],
        }
    }
    (runtime / ".cursor" / "hooks.json").write_text(json.dumps(payload), encoding="utf-8")
    final = tmp_path / "runtime"
    absolute_hook_commands(runtime, final=final)
    data = json.loads((runtime / ".cursor" / "hooks.json").read_text())
    commands = [entry["command"] for entries in data["hooks"].values() for entry in entries]
    assert all(command.startswith(f"python3 {final}") for command in commands), commands


def test_harness_specs_cover_the_three_supported_harnesses() -> None:
    assert set(HARNESS_SPECS) == {Harness.GROK_BUILD, Harness.CODEX, Harness.OPENCODE}
    assert {spec.binary for spec in HARNESS_SPECS.values()} == {"grok", "codex", "opencode"}


def test_user_target_honours_home_and_xdg(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("XDG_CONFIG_HOME", raising=False)
    assert user_target(HARNESS_SPECS[Harness.CODEX], tmp_path) == tmp_path / ".codex"
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "cfg"))
    assert user_target(HARNESS_SPECS[Harness.OPENCODE], tmp_path) == tmp_path / "cfg" / "opencode"
