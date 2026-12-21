"""bump.py contra un repositorio git real: detección, puerta --check, CHANGELOG y tag."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

if TYPE_CHECKING:
    from version.tests.version_git_repo import GitRepo

BUMP = Path(__file__).resolve().parents[1] / "bump.py"
spec = importlib.util.spec_from_file_location("bump_git", BUMP)
assert spec is not None and spec.loader is not None
bump: Any = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bump)


@pytest.fixture
def skills(repo: GitRepo) -> GitRepo:
    """main con dos skills; la rama de trabajo parte de ahí."""
    repo.skill("alpha", "1.0.0")
    repo.skill("beta", "2.0.0")
    repo.write("CHANGELOG.md", "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n")
    repo.commit("base")
    repo.git("checkout", "-q", "-b", "work")
    return repo


def run(repo: GitRepo, *args: str) -> int:
    return int(bump.main(["--root", str(repo.root), *args]))


def test_auto_bumps_only_changed_skills(skills: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    skills.skill("alpha", "1.0.0", "nuevo\n")
    skills.commit()
    skills.write("skills/beta/references/nota.md", "sin confirmar\n")
    assert run(skills, "--type", "minor", "--auto", "--base", "main", "-m", "detalle") == 0
    assert bump.read_skill_version(skills.root / "skills/alpha") == "1.1.0"
    assert bump.read_skill_version(skills.root / "skills/beta") == "2.1.0"
    changelog = (skills.root / "CHANGELOG.md").read_text(encoding="utf-8")
    unreleased = changelog.split("## [Unreleased]")[1].split("## [1.0.0]")[0]
    assert "- `alpha` 1.0.0 -> 1.1.0 (minor)" in unreleased
    assert "- `beta` 2.0.0 -> 2.1.0 (minor)" in unreleased
    assert "detalle" in unreleased
    assert "REPO: sin tag previo resoluble" in capsys.readouterr().out


def test_root_never_writes_the_changelog_of_this_checkout(skills: GitRepo) -> None:
    """Regresión: --root se ignoraba y la entrada acababa en el CHANGELOG del checkout."""
    own = Path(bump.ROOT) / "CHANGELOG.md"
    before = own.read_bytes()
    (skills.root / "CHANGELOG.md").unlink()
    assert run(skills, "--type", "fix", "--skills", "alpha") == 0
    assert own.read_bytes() == before
    text = (skills.root / "CHANGELOG.md").read_text(encoding="utf-8")
    assert text.startswith("# Changelog\n\n## [Unreleased]\n\n- `alpha` 1.0.0 -> 1.0.1 (patch)")


def test_changelog_without_unreleased_keeps_its_history(skills: GitRepo) -> None:
    skills.write("CHANGELOG.md", "# Changelog\n\n## [1.0.0] - 2026-01-01")
    bump.update_changelog([("alpha", "1.0.0", "2.0.0", "major")], None, skills.root)
    text = (skills.root / "CHANGELOG.md").read_text(encoding="utf-8")
    assert text.index("## [Unreleased]") < text.index("`alpha`") < text.index("## [1.0.0]")


def test_check_requires_a_bump_for_each_changed_skill(skills: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    check = ("--check", "--auto", "--base", "main")
    assert run(skills, *check) == 0
    assert "nada que exigir" in capsys.readouterr().out
    skills.skill("alpha", "1.0.0", "cambio\n")
    skills.skill("beta", "2.0.1", "cambio\n")
    skills.skill("gamma", "0.1.0")
    skills.commit()
    assert run(skills, *check) == 2
    out = capsys.readouterr().out
    assert "alpha sigue en 1.0.0 (sin bump vs main)" in out
    assert "CHECK OK: beta 2.0.0 -> 2.0.1" in out
    assert "CHECK NEW: gamma@0.1.0" in out
    skills.skill("alpha", "1.0.1", "cambio\n")
    assert run(skills, *check) == 0
    assert "CHECK: todo versionado" in capsys.readouterr().out
    skills.write("skills/alpha/SKILL.md", "sin version\n")
    assert run(skills, *check) == 2
    assert "sin linea 'version: X.Y.Z'" in capsys.readouterr().out


@pytest.mark.parametrize("extra", [["--auto"], ["--all"]])
def test_check_fails_when_the_base_is_missing(
    skills: GitRepo, capsys: pytest.CaptureFixture[str], extra: list[str]
) -> None:
    """Regresión: sin origin/main comparaba con otra base y salía «nada que exigir»."""
    skills.skill("alpha", "1.0.0", "cambio\n")
    skills.commit()
    skills.git("branch", "-D", "main")
    assert run(skills, "--check", *extra, "--base", "origin/main") == 1
    assert "origin/main" in capsys.readouterr().err


def test_check_fails_when_histories_are_unrelated(skills: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    skills.git("checkout", "-q", "--orphan", "other")
    skills.commit("sin historia común")
    assert run(skills, "--check", "--auto", "--base", "main") == 1
    assert "ERROR: git diff" in capsys.readouterr().err


def test_deleted_and_renamed_skills(skills: GitRepo) -> None:
    skills.git("rm", "-q", "-r", "skills/alpha")
    skills.write("skills/alpha/__pycache__/x.pyc", "residuo")
    skills.git("mv", "skills/beta", "skills/delta")
    assert bump.changed_paths("main", skills.root)[-1] == "skills/delta/SKILL.md"
    assert run(skills, "--check", "--auto", "--base", "main") == 0


def test_resolve_base_falls_back_only_when_applying(skills: GitRepo, tmp_path: Path) -> None:
    assert bump.resolve_base("origin/main", skills.root) == "main"
    skills.git("branch", "-D", "main")
    assert bump.resolve_base("origin/main", skills.root) == "HEAD"
    empty = tmp_path / "vacio"
    empty.mkdir()
    with pytest.raises(RuntimeError, match="sin base git"):
        bump.resolve_base("main", empty)


def test_tag_is_the_next_repository_version(skills: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    skills.git("tag", "v3.1.4")
    assert run(skills, "-t", "patch", "--all", "--tag", "--no-changelog") == 0
    assert "REPO: v3.1.4 -> v3.1.5" in capsys.readouterr().out
    assert skills.git("tag", "-l", "--format=%(contents:subject)", "v3.1.5") == "v3.1.5 (patch): alpha, beta"


def test_existing_tag_is_reported_without_traceback(
    skills: GitRepo, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    skills.git("tag", "v1.0.1")
    # git traduce sus mensajes: el texto en inglés solo es estable con LC_ALL=C.
    monkeypatch.setenv("LC_ALL", "C")
    monkeypatch.setattr(bump, "latest_repo_tag", lambda _root: "1.0.0")
    assert run(skills, "-t", "patch", "--skills", "alpha", "--tag", "--no-changelog") == 1
    assert "already exists" in capsys.readouterr().err


@pytest.mark.parametrize(
    ("args", "expected"),
    [
        ([], "indicar objetivo"),
        (["--all"], "--type es obligatorio"),
        (["--all", "--type", "enorme"], "magnitud desconocida"),
    ],
)
def test_usage_errors(skills: GitRepo, capsys: pytest.CaptureFixture[str], args: list[str], expected: str) -> None:
    assert run(skills, *args) == 1
    assert expected in capsys.readouterr().err


def test_nothing_to_bump_and_unversioned_skill(skills: GitRepo, capsys: pytest.CaptureFixture[str]) -> None:
    assert run(skills, "--auto", "--base", "main", "-t", "fix") == 0
    assert "nada que hacer" in capsys.readouterr().out
    skills.write("skills/alpha/SKILL.md", "sin version\n")
    assert run(skills, "--skills", "alpha", "-t", "fix") == 1
    with pytest.raises(ValueError, match="sin linea"):
        bump.write_skill_version(skills.root / "skills/alpha", "1.0.0")


def test_outside_a_repository_auto_is_an_error(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (tmp_path / "skills").mkdir()
    args: list[Any] = ["--root", str(tmp_path), "--auto", "-t", "fix"]
    assert bump.main(args) == 1
    assert "ERROR: sin base git resoluble" in capsys.readouterr().err
