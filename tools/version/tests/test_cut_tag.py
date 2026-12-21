"""cut_tag.py contra un repositorio temporal con un remoto local: nunca sale de tmp_path."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

if TYPE_CHECKING:
    from version.tests.version_git_repo import GitRepo

CUT = Path(__file__).resolve().parents[1] / "cut_tag.py"


def _load() -> Any:
    spec = importlib.util.spec_from_file_location("cut_tag_under_test", CUT)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


cut = _load()
NOTES = "# Changelog\n\n## [1.1.0] - 2026-01-02\n\n- nota\n\n## [1.0.0] - 2026-01-01\n\n- vieja\n"


@pytest.fixture
def release(repo: GitRepo, tmp_path: Path) -> GitRepo:
    repo.write("package.json", json.dumps({"version": "1.1.0"}))
    repo.write("CHANGELOG.md", NOTES)
    repo.commit("base")
    repo.git("tag", "v1.0.0")
    repo.git("tag", "v9.0.0-rc.1")
    repo.git("init", "-q", "--bare", str(tmp_path / "remote.git"))
    repo.git("remote", "add", "origin", str(tmp_path / "remote.git"))
    return repo


def run(repo: GitRepo, *args: str) -> int:
    return int(cut.main(["--root", str(repo.root), *args]))


def test_cut_simulates_then_tags_and_pushes(
    release: GitRepo, tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert run(release) == 0
    assert "would tag v1.1.0 (latest=1.0.0)" in capsys.readouterr().out
    assert "v1.1.0" not in release.git("tag")
    notes = tmp_path / "notes.md"
    assert run(release, "--apply", "--push", "--notes-file", str(notes)) == 0
    assert notes.read_text(encoding="utf-8") == "- nota\n"
    assert release.git("cat-file", "-t", "v1.1.0") == "tag"
    assert "refs/tags/v1.1.0" in release.git("ls-remote", "--tags", "origin")
    assert "refs/tags/v1.0.0" not in release.git("ls-remote", "--tags", "origin")
    assert run(release, "--apply") == 0
    assert "CUT: skip package=1.1.0 latest_tag=1.1.0" in capsys.readouterr().out
    states = [line for line in output.read_text(encoding="utf-8").splitlines() if line.startswith("status=")]
    assert states == ["status=dry_run", "status=published", "status=skipped"]


def test_git_failures_are_not_published(
    release: GitRepo, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    release.git("remote", "set-url", "origin", str(release.root / "missing.git"))
    assert run(release, "--apply", "--push") == 1
    assert "CUT: fail push_error" in capsys.readouterr().out
    monkeypatch.setattr(cut, "latest_tag", lambda _root: None)
    assert run(release, "--apply") == 1
    assert "CUT: fail git_error" in capsys.readouterr().out


def test_missing_notes_skip_or_fail(release: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    release.write("CHANGELOG.md", "# Changelog\n")
    assert run(release, "--apply") == 0
    assert "CUT: skip (notas vacías para 1.1.0)" in capsys.readouterr().out
    assert run(release, "--apply", "--strict-readiness") == 1
    assert "READINESS: fail reason=missing_or_empty_notes" in capsys.readouterr().out
    assert "v1.1.0" not in release.git("tag")


def test_readiness_names_each_reason(release: GitRepo, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    def reason() -> str:
        run(release, "--check-readiness")
        return capsys.readouterr().out

    notes = tmp_path / "notes.md"
    assert run(release, "--check-readiness", "--notes-file", str(notes)) == 0
    assert notes.read_text(encoding="utf-8") == "- nota\n"
    capsys.readouterr()
    release.write("CHANGELOG.md", NOTES.replace("2026-01-02", "2026-01-02 [YANKED]"))
    assert "reason=yanked" in reason()
    (release.root / "CHANGELOG.md").unlink()
    assert "reason=missing_changelog" in reason()
    release.write("CHANGELOG.md", NOTES)
    release.git("tag", "v1.1.0")
    assert "reason=already_tagged" in reason()
    release.write("package.json", '{"version": "2.0.0-beta.1"}')
    assert "refuse prerelease" in reason()
    assert run(release, "--apply") == 1
    assert "CUT: refuse prerelease" in capsys.readouterr().out


def test_check_repo_demands_a_version_ahead_of_the_tag(release: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    check = ("--check-repo", "--base", "main")
    release.git("checkout", "-q", "-b", "work")
    release.git("tag", "v1.1.0")
    assert run(release, *check) == 0
    release.write("docs/x.md", "no afecta\n")
    release.commit()
    assert run(release, *check) == 0
    release.write(".github/workflows/new.yml", "on: push\n")
    release.git("add", "-A")
    assert run(release, *check) == 1
    assert "package.json 1.1.0 no está por delante del tag 1.1.0" in capsys.readouterr().out
    release.commit()
    assert run(release, *check) == 1
    release.write("package.json", '{"version": "1.1.1"}')
    assert run(release, *check) == 0
    release.git("mv", "docs/x.md", "docs/y.md")
    assert run(release, *check) == 0


def test_check_repo_fails_without_its_base(release: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    """Regresión: con la base ausente git fallaba en silencio y la puerta daba OK."""
    release.git("tag", "v1.1.0")
    release.write(".github/workflows/new.yml", "on: push\n")
    release.commit()
    assert run(release, "--check-repo", "--base", "origin/missing") == 1
    assert "CHECK-REPO: fail git_error" in capsys.readouterr().out


def test_extract_notes_to_stdout_and_file(release: GitRepo, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert run(release, "--extract-notes", "1.0.0") == 0
    assert capsys.readouterr().out == "- vieja\n"
    target = tmp_path / "notes.md"
    assert run(release, "--extract-notes", "1.1.0", "--notes-file", str(target)) == 0
    assert target.read_text(encoding="utf-8") == "- nota\n"
    with pytest.raises(ValueError, match="notas vacías"):
        run(release, "--extract-notes", "3.0.0")


def test_versions_and_tags_that_are_not_semver(release: GitRepo, tmp_path: Path) -> None:
    release.write("package.json", '{"version": "1.1"}')
    with pytest.raises(ValueError, match="no semver"):
        run(release)
    assert cut.latest_tag(tmp_path) is None
    assert cut.should_cut("1.0.0", None)
    assert not cut.repo_bump_required(["package.json"], "1.0.0", None)
