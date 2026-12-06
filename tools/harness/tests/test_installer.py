"""Unified installer: runtime sync, harness links, diagnose, repair and verify."""

from __future__ import annotations

import json
import os
import shlex
import shutil
import signal
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.activation import Activation  # noqa: E402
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


def _new_release(tmp_path: Path, runtime: RuntimeManager) -> Path:
    source = tmp_path / "release-source"
    shutil.copytree(runtime.root, source)
    (source / "package.json").write_text(json.dumps({"version": "99.0.0"}), encoding="utf-8")
    return source


@pytest.mark.parametrize(
    ("checkpoint", "visible", "recovered"),
    [("before", False, False), ("after", True, False), ("confirmed", True, True)],
)
def test_activation_recovers_from_sigkill(tmp_path: Path, checkpoint: str, visible: bool, recovered: bool) -> None:
    runtime = _runtime(tmp_path)
    old_version = runtime.version()
    release = _new_release(tmp_path, runtime)
    child = """
import os
import signal
import sys
from pathlib import Path

from harness import activation, installer

def killed(*args):
    os.kill(os.getpid(), signal.SIGKILL)

checkpoint, release, destination = sys.argv[1:]
if checkpoint == "before":
    activation._exchange = killed
elif checkpoint == "after":
    installer._verify_runtime_candidate = killed
else:
    activate = activation.Activation.activate
    def confirmed(self, slot, verify):
        activate(self, slot, verify)
        killed()
    activation.Activation.activate = confirmed

installer.sync_runtime(Path(release), Path(destination), origin="release:99.0.0")
"""
    result = subprocess.run(
        [sys.executable, "-c", child, checkpoint, str(release), str(runtime.root)],
        env={**os.environ, "PYTHONPATH": str(ROOT / "tools")},
        check=False,
        timeout=20,
    )
    assert result.returncode == -signal.SIGKILL
    assert runtime.version() == ("99.0.0" if visible else old_version)
    assert runtime.digest_matches_manifest()
    with Activation(runtime.root).locked():
        assert runtime.version() == ("99.0.0" if recovered else old_version)
        assert runtime.digest_matches_manifest()


def test_runtime_rollback_cli_preserves_existing_harness_links(tmp_path: Path) -> None:
    runtime = _runtime(tmp_path)
    old_version = runtime.version()
    repo = tmp_path / "project"
    repo.mkdir()
    HarnessInstaller(runtime, Harness.CODEX, repo=repo).install()
    skill = repo / ".agents/skills/project-status/SKILL.md"
    original = skill.read_bytes()
    release = _new_release(tmp_path, runtime)
    (release / "skills/project-status/SKILL.md").write_bytes(b"new")
    sync_runtime(release, runtime.root, origin="release:99.0.0")
    assert skill.read_bytes() == b"new"
    # A retry of the same install must preserve the previous release for rollback.
    sync_runtime(release, runtime.root, origin="release:99.0.0")

    cli = ROOT / "tools/harness/installer_cli.py"
    result = subprocess.run(
        [sys.executable, str(cli), "runtime-rollback", "--runtime", str(runtime.root), "--json"],
        text=True,
        capture_output=True,
        check=True,
        timeout=20,
        cwd=repo,
    )
    assert json.loads(result.stdout)["version"] == old_version
    assert skill.read_bytes() == original
    assert runtime.digest_matches_manifest()


def test_failing_activation_health_check_restores_runtime(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    runtime = _runtime(tmp_path)
    old_version = runtime.version()
    release = _new_release(tmp_path, runtime)

    def fail_health_check(root: Path) -> None:
        assert root == runtime.root
        assert runtime.version() == "99.0.0"
        raise ValueError("candidate rejected")

    monkeypatch.setattr("harness.installer._verify_runtime_candidate", fail_health_check)
    with pytest.raises(ValueError, match="candidate rejected"):
        sync_runtime(release, runtime.root, origin="release:99.0.0")
    assert runtime.version() == old_version
    assert runtime.digest_matches_manifest()


def test_xdg_migration_keeps_legacy_links_and_resumes_after_interruption(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    legacy = _runtime(tmp_path)
    home = legacy.root.parent
    old_version = legacy.version()
    repo = tmp_path / "repo"
    repo.mkdir()
    HarnessInstaller(legacy, Harness.CODEX, repo=repo).install()
    HarnessInstaller(legacy, Harness.GROK_BUILD, scope=Scope.USER, home=home).install()
    link = repo / ".agents/skills/project-status/SKILL.md"
    original = link.read_bytes()
    release = _new_release(tmp_path, legacy)
    (release / "skills/project-status/SKILL.md").write_bytes(b"new")
    data = tmp_path / "xdg data"
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("XDG_DATA_HOME", str(data))
    alias = home / ".machineroom"
    active = data / "machineroom/current"
    manager = RuntimeManager(home=home)
    syncer = RuntimeSyncer(manager, _fetcher(tmp_path))

    def interrupt_publication(*_args: object) -> None:
        raise OSError("alias publication interrupted")

    with monkeypatch.context() as patch:
        patch.setattr(Activation, "publish_alias", interrupt_publication)
        with pytest.raises(OSError, match="alias publication interrupted"):
            syncer.install("99.0.0", source=release)
    assert alias.is_dir() and not alias.is_symlink()
    assert RuntimeManager(override=active).version() == old_version
    assert link.read_bytes() == original

    syncer.install("99.0.0", source=release)
    assert alias.is_symlink() and alias.resolve() == active
    assert link.read_bytes() == b"new"
    hooks = json.loads((active / ".cursor/hooks.json").read_text(encoding="utf-8"))
    command = hooks["hooks"]["sessionStart"][0]["command"]
    response = subprocess.run(shlex.split(command), cwd=repo, capture_output=True, check=True, timeout=10)
    assert "additional_context" in json.loads(response.stdout)
    backup_root = Activation(alias).store
    backups = [path for path in backup_root.iterdir() if (path / "skills/project-status/SKILL.md").is_file()]
    assert len(backups) == 1
    assert (backups[0] / "skills/project-status/SKILL.md").read_bytes() == original
    syncer.install("99.0.0", source=release)
    assert manager.rollback()["version"] == old_version
    assert link.read_bytes() == original
    grok = HarnessInstaller(manager, Harness.GROK_BUILD, scope=Scope.USER, home=home)
    assert grok.uninstall()["removed"] > 0
    assert grok.install()["status"] == "ok"


def test_xdg_install_retains_two_rollback_slots_and_preserves_older_backup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    home = tmp_path / "new-home"
    home.mkdir()
    data = tmp_path / "data"
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("XDG_DATA_HOME", str(data))
    original = _runtime(tmp_path)
    release = _new_release(tmp_path, original)
    manager = RuntimeManager(home=home)
    syncer = RuntimeSyncer(manager, _fetcher(tmp_path))
    for version in ("99.0.0", "99.0.1", "99.0.2", "99.0.3"):
        (release / "package.json").write_text(json.dumps({"version": version}), encoding="utf-8")
        syncer.install(version, source=release)
    active = data / "machineroom/current"
    assert manager.root == active
    assert manager.version() == "99.0.3"
    activation = Activation(active)
    slots = json.loads(activation.journal.read_text(encoding="utf-8"))["retained"]
    assert [RuntimeManager(override=activation.store / name).version() for name in slots] == ["99.0.2", "99.0.1"]
    assert any(
        RuntimeManager(override=path).version() == "99.0.0" for path in activation.store.iterdir() if path.is_dir()
    )
    assert manager.rollback()["version"] == "99.0.2"


def test_xdg_install_preserves_damaged_legacy_runtime_as_backup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    legacy = _runtime(tmp_path)
    home = legacy.root.parent
    release = _new_release(tmp_path, legacy)
    skill = Path("skills/project-status/SKILL.md")
    (legacy.root / skill).write_bytes(b"damaged")
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "data"))
    manager = RuntimeManager(home=home)
    RuntimeSyncer(manager, _fetcher(tmp_path)).install("99.0.0", source=release)
    assert manager.digest_matches_manifest()
    assert (manager.root / skill).read_bytes() != b"damaged"
    backups = [path / skill for path in Activation(home / ".machineroom").store.iterdir()]
    assert any(path.is_file() and path.read_bytes() == b"damaged" for path in backups)
    with pytest.raises(ValueError, match="no previous runtime release"):
        manager.rollback()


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
    target = repo / ".agents"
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


def test_codex_migrates_owned_legacy_links_and_preserves_foreign_skills(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    repo.mkdir()
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    installer.install()
    legacy = repo / ".codex"
    (repo / ".agents").rename(legacy)
    foreign = legacy / "skills" / "local-only"
    foreign.mkdir()
    assert installer.install()["migrated"] == len(catalog_skills(manager.root))
    assert installer.install()["migrated"] == 0
    assert list((legacy / "skills").iterdir()) == [foreign]
    assert "project-status" in installer.uninstall()["removed"]
    assert foreign.is_dir()


def test_codex_migration_rejects_foreign_legacy_collision(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    foreign = repo / ".codex" / "skills" / "project-status"
    foreign.mkdir(parents=True)
    installer = HarnessInstaller(manager, Harness.CODEX, repo=repo, scope=Scope.PROJECT)
    with pytest.raises(ValueError, match="foreign skill collision"):
        installer.install()
    assert foreign.is_dir()
    assert not (repo / ".agents").exists()


def test_codex_install_preserves_foreign_directory(tmp_path: Path) -> None:
    manager = _runtime(tmp_path)
    repo = tmp_path / "repo"
    foreign = repo / ".agents" / "skills" / "project-status"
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
    link = repo / ".agents" / "skills" / "project-status"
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
    (repo / ".agents" / "skills" / "project-status").unlink()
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
    (repo / ".agents" / "skills" / "project-status").unlink()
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
    assert user_target(HARNESS_SPECS[Harness.CODEX], tmp_path) == tmp_path / ".agents"
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "cfg"))
    assert user_target(HARNESS_SPECS[Harness.OPENCODE], tmp_path) == tmp_path / "cfg" / "opencode"
