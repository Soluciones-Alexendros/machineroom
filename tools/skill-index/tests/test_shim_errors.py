"""El shim de skill-index ante un `mr` que falla, y el frontmatter que lee por su cuenta."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import skill_index_load  # noqa: E402

GEN: Any = skill_index_load.get_generate_module()


def fake_mr(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, script: str) -> Path:
    binary = tmp_path / "mr"
    binary.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
    binary.chmod(0o755)
    monkeypatch.setenv("MR_BIN", str(binary))
    root = tmp_path / "repo"
    (root / "skills").mkdir(parents=True)
    return root


@pytest.mark.parametrize("flags", [["--json"], [], ["--check"], ["--sync-docs"], ["--check-existing"]])
def test_native_failure_is_reported_without_a_traceback(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], flags: list[str]
) -> None:
    root = fake_mr(tmp_path, monkeypatch, "echo 'indice roto' >&2; exit 1")
    assert GEN.main(["--root", str(root), *flags]) == 1
    assert "FAIL indice roto" in capsys.readouterr().err


def test_silent_native_failure_still_has_a_reason(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    root = fake_mr(tmp_path, monkeypatch, "exit 1")
    assert GEN.main(["--root", str(root), "--check-existing"]) == 1
    assert "mr validate fallo sin diagnostico" in capsys.readouterr().err
    with pytest.raises(RuntimeError, match="--print-index fallo"):
        GEN.build_index(root)


def test_drift_warns_and_only_check_fails(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    root = fake_mr(tmp_path, monkeypatch, 'case "$*" in *--check-index*) echo deriva; exit 1;; esac')
    assert GEN.main(["--root", str(root)]) == 0
    assert "WARN deriva" in capsys.readouterr().err
    assert GEN.main(["--root", str(root), "--check"]) == 1
    assert "FAIL deriva" in capsys.readouterr().err


def test_sync_docs_and_registry_check(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    root = fake_mr(tmp_path, monkeypatch, 'case "$*" in *--print-index*) echo \'{"skills": []}\';; esac')
    argv = ["--root", str(root)]
    assert GEN.main([*argv, "--check-registry"]) == 1
    assert "falta skills/registry.yaml" in capsys.readouterr().err
    assert GEN.main([*argv, "--sync-docs"]) == 0
    assert (root / "skills" / "registry.yaml").read_text(encoding="utf-8") == "schema_version: 1\nskills: []\n"
    assert GEN.main([*argv, "--check-registry"]) == 0
    assert GEN.main([*argv, "--json"]) == 0
    assert '{"skills": []}' in capsys.readouterr().out
    assert GEN.catalog_markdown(root).startswith("| Skill |")
    with pytest.raises(SystemExit) as caught:
        GEN.main([*argv, "--check", "--check-existing"])
    assert caught.value.code == 2


def test_binary_resolution(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("MR_BIN", str(tmp_path / "no"))
    with pytest.raises(GEN.IndexUnavailableError, match="no es un ejecutable"):
        GEN.resolve_binary(tmp_path)


def test_text_helpers() -> None:
    assert GEN.extract_region("sin marcas") is None
    assert GEN.normalize_catalog("| a | b |\n\n| :-- | --- |\ntexto\n") == "| a | b |\n| --- | --- |\ntexto\n"
    assert GEN.registry_keywords({"keywords": "a, b,"}) == ["a", "b"]
    assert GEN.registry_keywords({"keywords": 3}) == []
    assert GEN.yaml_scalar("a\nb") == '"a\\nb"'


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        (b"---\nname: x\ndescription: uno --- dos\nlicense: MIT\n---\ncuerpo\n", {"description": "uno --- dos"}),
        (b"---\nname: x\n", None),
        (b"name: x\n", None),
        (b"---\n- x\n---\n", None),
        (b"---\na: [\n---\n", None),
        (b"\xff", None),
    ],
)
def test_frontmatter_closes_only_at_line_start(tmp_path: Path, text: bytes, expected: dict[str, str] | None) -> None:
    path = tmp_path / "SKILL.md"
    path.write_bytes(text)
    loader = sys.modules[skill_index_load.load_skill_index.__module__]
    loaded = loader._frontmatter(path)
    generated = GEN.frontmatter(path)
    if expected is None:
        assert loaded is None
        assert generated == {}
    else:
        assert loaded == generated == {"name": "x", "license": "MIT", **expected}


def test_fallback_scan_tolerates_bad_input(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    loader = sys.modules[skill_index_load.load_skill_index.__module__]
    assert loader._scan_skills_fallback(tmp_path) == {"skills": []}
    for name, text in {
        "a": "---\nname: 3\ndescription: 4\nmetadata: x\n---\n",
        "b": "sin frontmatter",
        "c": "---\nname: c\nmetadata:\n  keywords: [it's, 3, null, true, {a: 1}]\n---\n",
    }.items():
        (tmp_path / "skills" / name).mkdir(parents=True)
        (tmp_path / "skills" / name / "SKILL.md").write_text(text, encoding="utf-8")
    intents = tmp_path / loader.INTENT_MAP
    intents.parent.mkdir(parents=True)
    for content in ("a: [", "[]", "intents: 3"):
        intents.write_text(content, encoding="utf-8")
        assert loader._triggers_by_skill(tmp_path) == {}
    intents.write_text(json.dumps({"intents": {"x": {"patterns": ["b", 1, "a"], "skills": ["c", 2]}, "y": 3}}))
    entries = loader._scan_skills_fallback(tmp_path)["skills"]
    assert [entry["name"] for entry in entries] == ["a", "c"]
    assert (entries[0]["description"], entries[0]["domain"], entries[0]["keywords"]) == ("", "", [])
    assert entries[1]["triggers"] == ["a", "b"]
    assert entries[1]["keywords"] == ['["it\'s"', "3", "None", "True", '{"a":1}]']
    assert "frontmatter YAML ilegible" in capsys.readouterr().err
