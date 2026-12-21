"""Runtime payload: refusals, rollback of a failed swap and the final hook path."""

from __future__ import annotations

import json
import os
import shlex
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import runtime  # noqa: E402
from harness.runtime import InstallFailure  # noqa: E402

VERSION = "1.2.3"


@pytest.fixture
def home(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    path = tmp_path / "home"
    path.mkdir()
    monkeypatch.setenv("HOME", str(path))
    monkeypatch.delenv("XDG_DATA_HOME", raising=False)
    return path


@pytest.fixture
def release(tmp_path: Path) -> Path:
    root = tmp_path / "release"
    for relative in (*runtime.PAYLOAD_DIRS, *runtime.PAYLOAD_CURSOR):
        (root / relative).mkdir(parents=True)
        (root / relative / "file").write_text("contenido", encoding="utf-8")
    for relative in runtime.PAYLOAD_FILES:
        (root / relative).parent.mkdir(parents=True, exist_ok=True)
        (root / relative).write_text("contenido", encoding="utf-8")
    (root / "package.json").write_text(json.dumps({"version": VERSION}), encoding="utf-8")
    hooks = {"hooks": {"sessionStart": [{"command": "mr hook session-start --protocol cursor"}]}}
    (root / ".cursor/hooks.json").write_text(json.dumps(hooks), encoding="utf-8")
    return root


def test_installed_hooks_name_the_final_runtime(home: Path, release: Path) -> None:
    """Regression: the commands kept the staging path, which the swap renames away."""
    target = home / ".machineroom"
    runtime.install_verified_runtime(release, target, VERSION)
    data = json.loads((target / ".cursor/hooks.json").read_text(encoding="utf-8"))
    argv = shlex.split(data["hooks"]["sessionStart"][0]["command"])
    assert argv == [str(target / "bin/mr"), "hook", "session-start", "--protocol", "cursor"]
    assert sorted(path.name for path in home.iterdir()) == [".machineroom"]


@pytest.mark.parametrize("version", ["1.2", "latest", "v1.2.3", ""])
def test_version_must_be_exact(home: Path, release: Path, version: str) -> None:
    with pytest.raises(InstallFailure, match="not an exact SemVer"):
        runtime.install_verified_runtime(release, home / ".machineroom", version)
    assert not list(home.iterdir())


@pytest.mark.parametrize(
    ("package", "expected"),
    [
        (None, "unreadable package.json"),
        ("{broken", "invalid package.json"),
        ("[]", "must be an object"),
        ('{"version": "9.9.9"}', "does not match package.json version 9.9.9"),
        ("{}", "does not match package.json version None"),
    ],
)
def test_home_requires_the_matching_package(home: Path, release: Path, package: str | None, expected: str) -> None:
    path = release / "package.json"
    path.unlink()
    if package is not None:
        path.write_text(package, encoding="utf-8")
    with pytest.raises(InstallFailure, match=expected):
        runtime.sync_payload(release, home / ".machineroom", origin=f"release:{VERSION}")
    assert not list(home.iterdir())


def test_destinations_that_are_never_written(release: Path) -> None:
    with pytest.raises(InstallFailure, match="inside source"):
        runtime.sync_payload(release, release / "nested", origin="sync")
    with pytest.raises(InstallFailure, match="privileged runtime rejected"):
        runtime.sync_payload(release, Path("/etc"), origin="sync")


@pytest.mark.parametrize("missing", ["skills", ".cursor/hooks", "tools/structured_failure.py"])
def test_incomplete_payload_names_component_and_release(home: Path, release: Path, missing: str) -> None:
    path = release / missing
    if path.is_dir():
        (path / "file").unlink()
        path.rmdir()
    else:
        path.unlink()
    with pytest.raises(InstallFailure, match=rf"{missing} \(release {VERSION}\)"):
        runtime.install_verified_runtime(release, home / ".machineroom", VERSION)
    assert not list(home.iterdir())


def test_failed_swap_restores_the_previous_runtime(home: Path, release: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    target = home / ".machineroom"
    runtime.install_verified_runtime(release, target, VERSION)
    before = (target / runtime.MANIFEST_NAME).read_bytes()
    (release / "skills/file").write_text("nuevo", encoding="utf-8")
    rename = Path.rename

    def fail_on_staging(self: Path, destination: Path) -> Path:
        if "-staging-" in self.name:
            raise OSError("disk full")
        return rename(self, destination)

    monkeypatch.setattr(Path, "rename", fail_on_staging)
    with pytest.raises(OSError, match="disk full"):
        runtime.install_verified_runtime(release, target, VERSION)
    assert (target / runtime.MANIFEST_NAME).read_bytes() == before
    assert (target / "skills/file").read_text(encoding="utf-8") == "contenido"
    assert sorted(path.name for path in home.iterdir()) == [".machineroom"]


def test_leftovers_of_a_dead_install_are_replaced(home: Path, release: Path) -> None:
    target = home / ".machineroom"
    runtime.install_verified_runtime(release, target, VERSION)
    for kind in ("staging", "backup"):
        stale = home / f".machineroom-{kind}-{os.getpid()}"
        stale.mkdir()
        (stale / "stale").touch()
    runtime.install_verified_runtime(release, target, VERSION)
    assert not (target / "stale").exists()
    assert sorted(path.name for path in home.iterdir()) == [".machineroom"]


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        (None, "unreadable hooks.json"),
        ('{"hooks": {"stop": [{"command": "python3 hook.py"}]}}', "must be an absolute bin/mr"),
        ('{"hooks": {"stop": [{}]}}', "must be an absolute bin/mr"),
    ],
)
def test_user_hooks_must_run_from_any_directory(release: Path, text: str | None, expected: str) -> None:
    path = release / ".cursor/hooks.json"
    path.unlink()
    if text is not None:
        path.write_text(text, encoding="utf-8")
    with pytest.raises(InstallFailure, match=expected):
        runtime.write_user_hooks_config(release)


def test_runtime_alias_is_accepted_only_when_managed(
    home: Path, release: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = home / ".machineroom"
    assert not runtime.managed_runtime_alias(home)
    current = runtime.runtime_current(home)
    assert current == home / ".local/share/machineroom/current"
    runtime.sync_payload(release, current, origin="sync")
    root.symlink_to(current)
    assert runtime.managed_runtime_alias(home)
    assert runtime.require_runtime() == current
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "data"))
    assert not runtime.managed_runtime_alias(home)
    with pytest.raises(InstallFailure, match="not a symlink"):
        runtime.require_runtime(home)
    monkeypatch.setenv("XDG_DATA_HOME", "relative")
    assert runtime.runtime_current(home) == current
    (current / "package.json").unlink()
    with pytest.raises(InstallFailure, match="runtime incomplete"):
        runtime.require_runtime(home)


def test_legacy_move_reports_the_state_it_leaves(home: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    legacy = runtime.legacy_runtime_root(home)
    legacy.mkdir()

    def denied(_self: Path, _target: Path) -> Path:
        raise PermissionError("denied")

    monkeypatch.setattr(Path, "rename", denied)
    with pytest.raises(InstallFailure, match="cannot move"):
        runtime.migrate_legacy_runtime(home)

    def halfway(_self: Path, target: Path) -> Path:
        target.mkdir()
        raise OSError("interrupted")

    monkeypatch.setattr(Path, "rename", halfway)
    with pytest.raises(InstallFailure, match="both paths inconsistent"):
        runtime.migrate_legacy_runtime(home)


def test_relative_links_replace_links_but_never_directories(tmp_path: Path) -> None:
    source = tmp_path / "runtime/skill"
    source.mkdir(parents=True)
    link = tmp_path / "user/skills/skill"
    for _ in range(2):
        runtime.make_relative_symlink(source, link)
        assert os.readlink(link) == "../../runtime/skill"
    real = tmp_path / "user/real"
    real.mkdir()
    with pytest.raises(InstallFailure, match="cannot replace non-symlink"):
        runtime.make_relative_symlink(source, real)
