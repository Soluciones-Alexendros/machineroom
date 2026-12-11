"""Tests for tools/skill-index/load.py (native generation + explicit fallback)."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from skill_index_load import get_generate_module, load_skill_index  # noqa: E402

ROUTE = ROOT / "tools" / "skill-router" / "route.py"
LOAD = ROOT / "tools" / "skill-index" / "load.py"

ROUTE_PROMPTS = [
    ("audita la salud del sistema", "local-maintenance"),
    ("configura husky y pre-commit", "project-status"),
    ("define la cobertura de tests con TDD", "plan-testing"),
    ("implementa una API backend con background jobs", "role-back"),
    ("implementa una ruta cliente con un formulario frontend", "role-front"),
    ("empaqueta la app en un paquete deb", "role-linux"),
]
ROUTE_INTENTIONS = {
    "quiero instalar las habilidades en Pi": ["project-machineroom"],
    "audita el repositorio": ["project-status"],
    "prepara un cambio con pruebas": ["plan-specification"],
    "audita el proyecto y prepara un cambio con pruebas": ["project-status", "plan-specification"],
    "qué tiempo hace mañana": [],
}


def load_module(name: str, path: Path) -> Any:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def seed_skill(root: Path, name: str = "demo-skill") -> None:
    root.mkdir(parents=True, exist_ok=True)
    (root / "package.json").write_text('{"name": "x", "version": "1.0.0"}', encoding="utf-8")
    skill = root / "skills" / name
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text(
        f"---\nname: {name}\ndescription: demo\nmetadata:\n  domain: plan\n---\n",
        encoding="utf-8",
    )


def require_binary(root: Path = ROOT) -> Any:
    gen = get_generate_module()
    if gen.resolve_binary(root) is None:
        pytest.skip("not_run: no mr binary (compila runtime/ o define MR_BIN)")
    return gen


def test_load_skill_index_reads_existing_index(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.chdir(tmp_path)
    seed_skill(tmp_path)
    (tmp_path / "skill-index.json").write_text(
        json.dumps({"version": "1.0.0", "skills": [{"name": "demo-skill"}]}),
        encoding="utf-8",
    )
    data = load_skill_index(tmp_path)
    assert [skill["name"] for skill in data["skills"]] == ["demo-skill"]


def test_load_skill_index_generates_with_native(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.chdir(tmp_path)
    require_binary(tmp_path)
    seed_skill(tmp_path)
    (tmp_path / "package.json").write_text('{"name": "x", "version": "1.0.0"}', encoding="utf-8")
    data = load_skill_index(tmp_path)
    assert [skill["name"] for skill in data["skills"]] == ["demo-skill"]
    assert (tmp_path / "skill-index.json").is_file()


def test_load_skill_index_falls_back_without_runtime(tmp_path: Path, monkeypatch: Any, capsys: Any) -> None:
    monkeypatch.chdir(tmp_path)
    seed_skill(tmp_path)
    gen = get_generate_module()
    monkeypatch.setattr(gen, "resolve_binary", lambda root=None: None)
    data = load_skill_index(tmp_path)
    assert [skill["name"] for skill in data["skills"]] == ["demo-skill"]
    assert not (tmp_path / "skill-index.json").exists()
    assert "not_run" in capsys.readouterr().err


def test_load_skill_index_generator_failure_surfaces(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.chdir(tmp_path)
    gen = get_generate_module()

    def boom(_root: Path) -> dict[str, Any]:
        raise RuntimeError("generator exploded")

    monkeypatch.setattr(gen, "ensure_index", boom)
    with pytest.raises(RuntimeError, match="generator exploded"):
        load_skill_index(tmp_path)


def test_load_skill_index_missing_index_degraded_scan(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.chdir(tmp_path)
    gen = get_generate_module()
    monkeypatch.setattr(gen, "resolve_binary", lambda root=None: None)
    (tmp_path / "skills").mkdir()
    data = load_skill_index(tmp_path)
    assert data["skills"] == []
    assert not (tmp_path / "skill-index.json").exists()


def test_load_skill_index_ignores_foreign_cwd_index(tmp_path: Path, monkeypatch: Any) -> None:
    """CWD skill-index.json must not shadow or replace the repo catalog."""
    repo = tmp_path / "repo"
    seed_skill(repo, "from-repo")
    cwd = tmp_path / "cwd"
    cwd.mkdir()
    (cwd / "skill-index.json").write_text(
        json.dumps({"version": "1.0.0", "skills": [{"name": "from-cwd"}]}),
        encoding="utf-8",
    )
    monkeypatch.chdir(cwd)
    data = load_skill_index(repo)
    names = [skill["name"] for skill in data["skills"]]
    assert "from-repo" in names
    assert "from-cwd" not in names

    (repo / "skill-index.json").write_text(
        json.dumps({"version": "1.0.0", "skills": [{"name": "from-repo-index"}]}),
        encoding="utf-8",
    )
    data = load_skill_index(repo)
    assert data["skills"][0]["name"] == "from-repo-index"


def test_fallback_entries_match_native_index() -> None:
    """Without a divergence: the frontmatter scan equals the Rust index entries."""
    gen = get_generate_module()
    if gen.resolve_binary(ROOT) is None:
        pytest.skip("not_run: no mr binary (compila runtime/ o define MR_BIN)")
    load_mod = load_module("skill_index_load_impl", LOAD)
    native = gen.build_index(ROOT)
    fallback = load_mod._scan_skills_fallback(ROOT)
    assert fallback["skills"] == native["skills"]


def test_fallback_alone_routes_route_prompts(monkeypatch: Any) -> None:
    """The degraded path must score the real catalog, not name-only entries."""
    load_mod = load_module("skill_index_load_impl", LOAD)
    route = load_module("route_fallback_test", ROUTE)
    fallback = load_mod._scan_skills_fallback(ROOT)
    monkeypatch.setattr(route, "load_index", lambda: fallback)
    for prompt, expected in ROUTE_PROMPTS:
        ranked = route.route(prompt, top=1)
        assert ranked, prompt
        assert ranked[0][1]["name"] == expected, prompt
        assert ranked[0][0] > 0, prompt
    for text, expected in ROUTE_INTENTIONS.items():
        assert [skill["name"] for _score, skill in route.route(text)] == expected, text
