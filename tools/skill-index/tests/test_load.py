"""Tests for tools/skill-index/load.py (native generation + explicit fallback)."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from skill_index_load import get_generate_module, load_skill_index  # noqa: E402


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
