"""skills/registry.yaml is generated, deterministic and never hand-edited."""

from __future__ import annotations

import hashlib
import importlib.util
import os
from pathlib import Path
from typing import Any

import yaml

GEN = Path(__file__).resolve().parents[1] / "generate.py"
ROOT = Path(__file__).resolve().parents[3]

SKILL = """---
name: {name}
description: Fixture skill for the registry. Use when testing. Not for production.
license: MIT
metadata:
  author: Soluciones-Alexendros
  version: "1.2.3"
  domain: role
  type: atomic
  language: en
  keywords:
    - {name}
    - fixture
compatibility: grok-build, codex, opencode
---
# {name}
"""


def load() -> Any:
    spec = importlib.util.spec_from_file_location("skill_index_generate", GEN)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def seed(root: Path) -> None:
    (root / "package.json").write_text('{"name": "x", "version": "10.2.0"}', encoding="utf-8")
    for name in ("role-b", "role-a"):
        skill = root / "skills" / name
        (skill / "references").mkdir(parents=True)
        (skill / "SKILL.md").write_text(SKILL.format(name=name), encoding="utf-8")
        (skill / "references" / "notes.md").write_text(f"{name}\n", encoding="utf-8")
    script = root / "skills" / "role-a" / "scripts" / "run.sh"
    script.parent.mkdir(parents=True)
    script.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    script.chmod(0o755)


def test_generator_is_idempotent(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    first = mod.write_registry(tmp_path).read_bytes()
    second = mod.write_registry(tmp_path).read_bytes()
    assert first == second
    assert first.decode("utf-8").count("schema_version: 1") == 1


def test_registry_schema_and_modes(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    data = yaml.safe_load(mod.registry_yaml(tmp_path))
    assert data["schema_version"] == 1
    assert [entry["name"] for entry in data["skills"]] == ["role-a", "role-b"]
    entry = data["skills"][0]
    assert entry["version"] == "1.2.3"
    assert entry["domain"] == "role"
    assert entry["type"] == "atomic"
    assert entry["compatibility"] == "grok-build, codex, opencode"
    assert entry["keywords"] == ["role-a", "fixture"]
    assert entry["entry"] == "skills/role-a/SKILL.md"
    files = {item["path"]: item for item in entry["files"]}
    assert list(files) == sorted(files)
    assert set(files) == {"SKILL.md", "references/notes.md", "scripts/run.sh"}
    assert files["scripts/run.sh"]["mode"] == "100755"
    assert files["SKILL.md"]["mode"] == "100644"
    payload = (tmp_path / "skills/role-a/SKILL.md").read_bytes()
    assert files["SKILL.md"]["sha256"] == hashlib.sha256(payload).hexdigest()


def test_committed_registry_is_current() -> None:
    mod = load()
    committed = ROOT / "skills" / "registry.yaml"
    assert committed.is_file(), "skills/registry.yaml is not committed"
    assert committed.read_text(encoding="utf-8") == mod.registry_yaml(ROOT)
    assert mod.registry_errors(ROOT) == []


def test_drift_after_frontmatter_change_without_regenerating(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    mod.write_registry(tmp_path)
    assert mod.registry_errors(tmp_path) == []
    md = tmp_path / "skills" / "role-a" / "SKILL.md"
    md.write_text(SKILL.format(name="role-a").replace('"1.2.3"', '"1.3.0"'), encoding="utf-8")
    errors = mod.registry_errors(tmp_path)
    assert errors == [
        "[catalog] registry desincronizado: skills/registry.yaml distinto del generador"
    ]


def test_check_registry_flag_does_not_rewrite(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    mod.write_registry(tmp_path)
    md = tmp_path / "skills" / "role-b" / "SKILL.md"
    md.write_text(SKILL.format(name="role-b").replace("Fixture skill", "Changed"), encoding="utf-8")
    before = (tmp_path / "skills" / "registry.yaml").read_bytes()
    assert mod.main(["--check-registry", "--root", str(tmp_path)]) == 1
    assert (tmp_path / "skills" / "registry.yaml").read_bytes() == before


def test_registry_skips_local_residue(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    skill = tmp_path / "skills" / "role-a"
    (skill / "__pycache__").mkdir()
    (skill / "__pycache__" / "cached.pyc").write_bytes(b"junk")
    (skill / "scripts" / "clean-routine-20261210-043738.json").write_text("{}", encoding="utf-8")
    (skill / "scripts" / "audit-quick-20261210-043738.json").write_text("{}", encoding="utf-8")
    paths = [item["path"] for item in mod.build_registry(tmp_path)["skills"][0]["files"]]
    assert not any(
        "__pycache__" in path or "clean-routine-" in path or "audit-quick-" in path
        for path in paths
    )
    # A stable tree keeps the registry byte-identical across runs.
    first = mod.write_registry(tmp_path).read_bytes()
    assert mod.write_registry(tmp_path).read_bytes() == first


def test_mode_follows_the_executable_bit(tmp_path: Path) -> None:
    mod = load()
    seed(tmp_path)
    script = tmp_path / "skills" / "role-a" / "scripts" / "run.sh"
    os.chmod(script, 0o644)
    files = {item["path"]: item for item in mod.build_registry(tmp_path)["skills"][0]["files"]}
    assert files["scripts/run.sh"]["mode"] == "100644"
