"""Tests de tools/validate/release_coherence.py y cut_tag.py."""

import argparse
import importlib.util
import json
from pathlib import Path
from typing import Any

import pytest

COH = Path(__file__).resolve().parents[1] / "release_coherence.py"
CUT = Path(__file__).resolve().parents[2] / "version" / "cut_tag.py"


def load(path: Path, name: str) -> Any:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def fixture_root(
    tmp_path: Path,
    readme_version: str,
    package_version: str,
    overrides: dict[str, str] | None = None,
) -> Path:
    """Repositorio mínimo y coherente; solo varía la versión de README/package."""
    ov = overrides or {}
    py_ver = ov.get("pyproject", package_version)
    lk_ver = ov.get("lock", package_version)
    uv_ver = ov.get("uv", package_version)
    (tmp_path / "package.json").write_text(json.dumps({"name": "t", "version": package_version}), encoding="utf-8")
    (tmp_path / "README.md").write_text(f"# t\n\nVersión **{readme_version}**. Skills.\n", encoding="utf-8")
    (tmp_path / "pyproject.toml").write_text(f'[project]\nname = "t"\nversion = "{py_ver}"\n', encoding="utf-8")
    lock_doc = {
        "name": "t",
        "version": lk_ver,
        "lockfileVersion": 3,
        "packages": {"": {"name": "t", "version": lk_ver}},
    }
    (tmp_path / "package-lock.json").write_text(json.dumps(lock_doc), encoding="utf-8")
    uv_text = f'version = 1\n\n[[package]]\nname = "machineroom"\nversion = "{uv_ver}"\n'
    (tmp_path / "uv.lock").write_text(uv_text, encoding="utf-8")
    (tmp_path / "CHANGELOG.md").write_text(
        f"# Changelog\n\n## [Unreleased]\n\n- pending\n\n## [{package_version}] - 2026-10-26\n\n- x\n",
        encoding="utf-8",
    )
    wf = tmp_path / ".github" / "workflows"
    wf.mkdir(parents=True)
    (wf / "ci.yml").write_text(
        "name: ci\non: push\npermissions:\n  contents: read\njobs:\n"
        "  ok:\n    runs-on: ubuntu-latest\n    timeout-minutes: 5\n"
        "    steps:\n      - run: echo ok\n",
        encoding="utf-8",
    )
    return tmp_path


def run_coherence(coh: Any, root: Path) -> list[str]:
    coh.ERRORS.clear()
    version = coh.package_version(root)
    coh.check_readme_version(root, version)
    coh.check_pyproject_version(root, version)
    coh.check_package_lock_version(root, version)
    coh.check_uv_lock_version(root, version)
    coh.check_changelog(root, version, False)
    coh.check_workflows(root)
    return list(coh.ERRORS)


def test_readme_version_mismatch_fails(tmp_path: Path) -> None:
    """README «Versión **5.1.0**» con package.json 6.0.0 debe fallar."""
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "5.1.0", "6.0.0")
    errors = run_coherence(coh, root)
    assert any("README.md declara Versión **5.1.0**" in e for e in errors), errors


def test_prerelease_fixture_parses(tmp_path: Path) -> None:
    """7.0.0-alpha.0 es semver válido; 7.0.0a0 en pyproject y uv.lock equivale."""
    coh = load(COH, "release_coherence_pre")
    root = fixture_root(
        tmp_path,
        "7.0.0-alpha.0",
        "7.0.0-alpha.0",
        {"pyproject": "7.0.0a0", "uv": "7.0.0a0"},
    )
    assert run_coherence(coh, root) == []


def test_stable_7_0_0_release_gate_passes(tmp_path: Path) -> None:
    """7.0.0 estable con sección CHANGELOG pasa el gate de publicación."""
    coh = load(COH, "release_coherence_700")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    assert coh.run_coherence(root, release_gate=True) == 0
    assert coh.ERRORS == []


def test_release_gate_rejects_prerelease(tmp_path: Path) -> None:
    """El prerelease sigue parseando; --release-gate exige sección estable."""
    coh = load(COH, "release_coherence_gate_pre")
    root = fixture_root(
        tmp_path,
        "7.0.0-alpha.1",
        "7.0.0-alpha.1",
        {"pyproject": "7.0.0a1", "uv": "7.0.0a1"},
    )
    assert run_coherence(coh, root) == []
    assert coh.run_coherence(root, release_gate=True) == 1
    assert any("versión estable" in e for e in coh.ERRORS), coh.ERRORS


def test_missing_stable_section_fails_always(tmp_path: Path) -> None:
    """La versión de los manifiestos debe tener sección de changelog siempre."""
    coh = load(COH, "release_coherence_gate_missing")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    (root / "CHANGELOG.md").write_text(
        "# Changelog\n\n## [Unreleased]\n\n- pending\n",
        encoding="utf-8",
    )
    assert coh.run_coherence(root, release_gate=False) == 1
    assert coh.run_coherence(root, release_gate=True) == 1
    assert any("no tiene sección [7.0.0]" in e for e in coh.ERRORS), coh.ERRORS


def test_stable_6_1_0_still_parses(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence_stable")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0")
    assert run_coherence(coh, root) == []


def test_cut_allows_stable_7_0_0_dry_run(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """v7.0.0 se anuncia en dry-run y no se crea el tag."""
    cut = load(CUT, "cut_tag_stable")
    (tmp_path / "package.json").write_text(
        json.dumps({"name": "t", "version": "7.0.0"}),
        encoding="utf-8",
    )
    (tmp_path / "CHANGELOG.md").write_text(
        "# Changelog\n\n## [7.0.0] - 2026-10-29\n\n- stable\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(cut, "latest_tag", lambda root: None)
    monkeypatch.setattr(cut, "git", lambda *args, **kwargs: (_ for _ in ()).throw(AssertionError("git")))
    monkeypatch.setattr(cut, "write_output", lambda **kwargs: None)
    args = argparse.Namespace(
        root=tmp_path,
        apply=False,
        push=False,
        notes_file=None,
        dry_run=True,
        strict_readiness=False,
    )
    assert cut.is_prerelease("7.0.0") is False
    assert cut.cmd_cut(args) == 0
    assert cut.cmd_readiness(args) == 0


def test_cut_refuses_prerelease_stable_tag(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    cut = load(CUT, "cut_tag_pre")
    (tmp_path / "package.json").write_text(
        json.dumps({"name": "t", "version": "7.0.0-alpha.0"}),
        encoding="utf-8",
    )
    (tmp_path / "CHANGELOG.md").write_text(
        "# Changelog\n\n## [7.0.0-alpha.0] - 2026-10-29\n\n- breaking\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(cut, "latest_tag", lambda root: "6.1.0")
    monkeypatch.setattr(cut, "git", lambda *args, **kwargs: None)
    monkeypatch.setattr(cut, "write_output", lambda **kwargs: None)
    args = argparse.Namespace(
        root=tmp_path,
        apply=True,
        push=False,
        notes_file=None,
        dry_run=False,
        strict_readiness=False,
    )
    assert cut.cmd_cut(args) == 1
    assert cut.cmd_readiness(args) == 1


def test_readme_version_matches_package(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.0.0", "6.0.0")
    assert run_coherence(coh, root) == []


def test_v02_pyproject_drift_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0", {"pyproject": "6.0.0"})
    errors = run_coherence(coh, root)
    assert any("pyproject.toml" in e for e in errors), errors


def test_v02_package_lock_drift_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0", {"lock": "5.0.0"})
    errors = run_coherence(coh, root)
    assert any("package-lock.json" in e for e in errors), errors


def test_v02_uv_lock_drift_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0", {"uv": "6.0.0"})
    errors = run_coherence(coh, root)
    assert any("uv.lock" in e for e in errors), errors


def test_v04_skill_metadata_not_tied_to_global(tmp_path: Path) -> None:
    """Skills conservan metadata.version propio; no se exige igualdad global."""
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0")
    skill = root / "skills" / "demo"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text(
        '---\nname: demo\nmetadata:\n  version: "9.9.9"\n---\n',
        encoding="utf-8",
    )
    assert run_coherence(coh, root) == []


def test_v05_check_does_not_modify_files(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "6.1.0", "6.1.0")
    before = (root / "package.json").read_text(encoding="utf-8")
    assert run_coherence(coh, root) == []
    assert (root / "package.json").read_text(encoding="utf-8") == before


def test_repo_head_passes_readme_version() -> None:
    """El README real del repo declara la versión de package.json."""
    coh = load(COH, "release_coherence")
    root = COH.resolve().parents[2]
    coh.ERRORS.clear()
    coh.check_readme_version(root, coh.package_version(root))
    assert coh.ERRORS == []


def test_changelog_em_dash_rejected() -> None:
    coh = load(COH, "release_coherence")
    coh.ERRORS.clear()
    sections = coh.changelog_sections("# Changelog\n\n## [2.0.0] — 2026-09-27\n\n- x\n")
    assert "2.0.0" not in sections
    assert any("inválido" in e for e in coh.ERRORS)


def test_yanked_section() -> None:
    cut = load(CUT, "cut_tag")
    text = "## [1.2.3] - 2026-01-01 [YANKED]\n\nnotas\n"
    try:
        cut.extract_notes(text, "1.2.3")
    except ValueError as e:
        assert "YANKED" in str(e)
    else:
        raise AssertionError("debió rechazar yanked")


def test_extract_notes_ok() -> None:
    cut = load(CUT, "cut_tag")
    text = "## [Unreleased]\n\n## [2.2.0] - 2026-09-30\n\n### Added\n\n- foo\n\n## [2.0.0] - 2026-09-27\n\n- old\n"
    notes = cut.extract_notes(text, "2.2.0")
    assert "foo" in notes
    assert "old" not in notes


def test_should_cut() -> None:
    cut = load(CUT, "cut_tag")
    assert cut.should_cut("2.2.0", "2.0.0")
    assert not cut.should_cut("2.0.0", "2.0.0")
    assert not cut.should_cut("1.9.0", "2.0.0")


def test_cmd_cut_apply_skips_when_notes_missing(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Main release job must not fail red when CHANGELOG lacks [package.version]."""

    cut = load(CUT, "cut_tag")
    (tmp_path / "package.json").write_text(json.dumps({"name": "t", "version": "5.1.0"}), encoding="utf-8")
    (tmp_path / "CHANGELOG.md").write_text(
        "# Changelog\n\n## [Unreleased]\n\n- pending\n\n## [5.0.0] - 2026-10-17\n\n- old\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(cut, "latest_tag", lambda root: "5.0.0")
    monkeypatch.setattr(cut, "write_output", lambda **kwargs: None)
    args = argparse.Namespace(
        root=tmp_path,
        apply=True,
        push=False,
        notes_file=None,
        dry_run=False,
        strict_readiness=False,
    )
    assert cut.cmd_cut(args) == 0


def _template(root: Path, literal: list[str], divergent: list[str]) -> Path:
    tpl = root / "templates" / "product"
    tpl.mkdir(parents=True, exist_ok=True)
    (tpl / "README.md").write_text("# plantilla\n", encoding="utf-8")
    (tpl / ".template-sync.json").write_text(json.dumps({"literal": literal, "divergent": divergent}), encoding="utf-8")
    return tpl


def test_template_sync_declared_divergent_passes(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence_tpl_ok")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    _template(root, [], ["README.md"])
    assert coh.run_coherence(root) == 0, coh.ERRORS


def test_template_sync_undeclared_shared_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence_tpl_undeclared")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    _template(root, [], [])
    assert coh.run_coherence(root) == 1
    assert any("fichero compartido sin declarar" in e for e in coh.ERRORS), coh.ERRORS


def test_template_sync_literal_divergence_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence_tpl_literal")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    _template(root, ["README.md"], [])
    assert coh.run_coherence(root) == 1
    assert any("literal diverge" in e for e in coh.ERRORS), coh.ERRORS


def _changelog(root: Path, *headings: str) -> None:
    sections = "".join(f"## [{name}]{'' if name == 'Unreleased' else ' - 2026-10-26'}\n\n- x\n\n" for name in headings)
    (root / "CHANGELOG.md").write_text(f"# Changelog\n\n{sections}", encoding="utf-8")


def test_changelog_out_of_order_fails(tmp_path: Path) -> None:
    """M14/N2: the shape 11.3.1 shipped with (11.0.1 above 11.1.0, Unreleased mid-file)."""
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "11.3.1", "11.3.1")
    _changelog(root, "11.3.1", "11.0.1", "11.1.0", "Unreleased", "11.0.0")
    errors = run_coherence(coh, root)
    assert any("[Unreleased] debe ser la primera" in e for e in errors), errors
    assert any("[11.0.1] aparece antes que [11.1.0]" in e for e in errors), errors


def test_changelog_descending_semver_with_prereleases_passes(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "7.0.0", "7.0.0")
    _changelog(root, "Unreleased", "7.0.0", "7.0.0-alpha.1", "7.0.0-alpha.0", "6.10.0", "6.9.0")
    assert run_coherence(coh, root) == []


def test_changelog_section_newer_than_manifests_fails(tmp_path: Path) -> None:
    coh = load(COH, "release_coherence")
    root = fixture_root(tmp_path, "11.3.1", "11.3.1")
    _changelog(root, "Unreleased", "12.0.0", "11.3.1")
    errors = run_coherence(coh, root)
    assert any("posterior a la versión de los manifiestos 11.3.1" in e for e in errors), errors


PIN = "a" * 40
WORKFLOW = """name: x
permissions:
  contents: read
jobs:
  uno:
    timeout-minutes: 5
    steps:
      - uses: %s
"""


def run(root: Path) -> str:
    coh = load(COH, "release_coherence_rules")
    code = coh.run_coherence(root)
    assert code == (1 if coh.ERRORS else 0)
    return "\n".join(coh.ERRORS)


@pytest.fixture
def root(tmp_path: Path) -> Path:
    fixture_root(tmp_path, "7.0.0", "7.0.0")
    (tmp_path / "runtime").mkdir()
    (tmp_path / "runtime" / "Cargo.toml").write_text(
        '[workspace]\nversion = "1"\n[package]\nname = "x"\nversion = "7.0.0"\n', encoding="utf-8"
    )
    (tmp_path / "runtime" / "Cargo.lock").write_text(
        '[[package]]\nname = "otro"\nversion = "1.0.0"\n[[package]]\nname = "machineroom-runtime"\nversion = "7.0.0"\n',
        encoding="utf-8",
    )
    return tmp_path


def test_the_fixture_is_coherent(root: Path) -> None:
    assert run(root) == ""


@pytest.mark.parametrize(
    ("rel", "text", "expected"),
    [
        ("package.json", None, "falta package.json"),
        ("package.json", "{", "package.json no es JSON válido"),
        ("package.json", "[]", "package.json no es un objeto JSON"),
        ("package.json", '{"version": "7"}', "package.json version no semver: '7'"),
        ("README.md", None, "falta README.md"),
        ("README.md", "x\n", "README.md sin línea 'Versión **X.Y.Z**'"),
        ("pyproject.toml", None, "falta tools/pyproject.toml"),
        ("pyproject.toml", "[project]\nversion = 7\n", "pyproject.toml version no semver"),
        ("pyproject.toml", '[tool.x]\nversion = "7.0.0"\n', "pyproject.toml sin version en [project]"),
        ("pyproject.toml", '[project]\nversion = "7.0.1"\n', "pyproject.toml version 7.0.1 != "),
        ("runtime/Cargo.toml", '[package]\nversion = "7"\n', "runtime/Cargo.toml version no semver"),
        ("runtime/Cargo.toml", '[dependencies]\nversion = "7.0.0"\n', "sin version en [package]"),
        ("runtime/Cargo.toml", '[package]\nversion = "7.0.1"\n', "runtime/Cargo.toml version 7.0.1 != "),
        ("runtime/Cargo.lock", 'name = "machineroom-runtime"\nversion = 7\n', "machineroom-runtime ilegible"),
        ("runtime/Cargo.lock", 'name = "otro"\nversion = "7.0.0"\n', "sin paquete machineroom-runtime"),
        ("runtime/Cargo.lock", 'name = "machineroom-runtime"\nversion = "7.0.1"\n', "machineroom-runtime 7.0.1 != "),
        ("package-lock.json", None, "falta package-lock.json"),
        ("package-lock.json", "{", "package-lock.json no es JSON válido"),
        ("package-lock.json", '{"version": "7.0.0"}', "packages[''].version  != "),
        ("package-lock.json", '{"version": "7.0.1"}', "package-lock.json version 7.0.1 != "),
        ("uv.lock", None, "falta tools/uv.lock"),
        ("uv.lock", 'name = "machineroom"', "uv.lock: machineroom sin version"),
        ("uv.lock", 'name = "machineroom"\nx = 1\n', "uv.lock: version de machineroom ilegible"),
        ("uv.lock", "", "uv.lock sin paquete machineroom"),
        ("CHANGELOG.md", None, "falta CHANGELOG.md"),
        ("CHANGELOG.md", "# x\n", "CHANGELOG.md sin [Unreleased] ni sección"),
        ("CHANGELOG.md", "## [7.0.0] - 2026-01-01 [YANKED]\n\n- x\n", "7.0.0 está YANKED"),
        ("CHANGELOG.md", "## [7.0.0] - 2026-01-01\n", "notas vacías para 7.0.0"),
        ("CHANGELOG.md", "## [7.0.0] - ayer\n", "encabezado de changelog inválido"),
        (".github/workflows/ci.yml", "a: [\n", "YAML inválido"),
        (".github/workflows/ci.yml", "- a\n", "workflow no es un mapping"),
        (".github/workflows/ci.yml", "jobs: {}\n", "falta permissions de workflow"),
        (".github/workflows/ci.yml", "permissions: {}\njobs: [a]\n", "jobs inválidos"),
        (
            ".github/workflows/ci.yml",
            "permissions: {}\njobs: {a: {steps: []}, b: {uses: ./x.yml}, c: 1}\n",
            "job 'a' sin timeout-minutes",
        ),
        (".github/workflows/ci.yml", WORKFLOW % "actions/checkout@v4", "uses sin SHA de 40 hex: actions/checkout@v4"),
        (".github/workflows/ci.yml", WORKFLOW % "actions/checkout", "uses sin ref: actions/checkout"),
    ],
)
def test_each_rule_is_reported(root: Path, rel: str, text: str | None, expected: str) -> None:
    path = root / rel
    if text is None:
        path.unlink()
    else:
        path.write_text(text, encoding="utf-8")
    assert expected in run(root)


@pytest.mark.parametrize("action", [f"actions/checkout@{PIN}", "./.github/actions/x", "docker://alpine"])
def test_accepted_actions(root: Path, action: str) -> None:
    (root / ".github" / "workflows" / "ci.yml").write_text(WORKFLOW % action, encoding="utf-8")
    assert run(root) == ""


def test_missing_workflows_directory(root: Path) -> None:
    (root / ".github" / "workflows" / "ci.yml").unlink()
    (root / ".github" / "workflows").rmdir()
    assert run(root) == "falta .github/workflows"


def test_template_manifest_problems(root: Path) -> None:
    template = root / "templates" / "product"
    template.mkdir(parents=True)
    manifest = template / ".template-sync.json"
    manifest.write_text("{", encoding="utf-8")
    assert ".template-sync.json no es JSON válido" in run(root)
    manifest.write_text(json.dumps({"literal": ["a"], "divergent": ["a"]}), encoding="utf-8")
    text = run(root)
    assert "ficheros en literal y divergent a la vez: ['a']" in text
    assert "declarado pero no compartido (revisa el manifiesto): a" in text
