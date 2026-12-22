"""Tests de tools/validate/schema_ssot.py (una definición por concepto)."""

from __future__ import annotations

import importlib.util
import json
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
SCHEMA_SSOT = Path(__file__).resolve().parents[1] / "schema_ssot.py"
COMMON = ROOT / "tools" / "contracts" / "schemas" / "common.schema.json"
COMMON_ID = "https://machineroom.local/schemas/common.schema.json"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("schema_ssot_test", SCHEMA_SSOT)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def _schema(root: Path, name: str, data: dict[str, Any]) -> Path:
    path = root / "tools" / "contracts" / "schemas" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def _seed_common(root: Path) -> None:
    target = root / "tools" / "contracts" / "schemas" / "common.schema.json"
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(COMMON, target)


def test_repository_shares_every_concept() -> None:
    mod = load()
    assert mod.run(ROOT) == 0, "\n".join(mod.ERRORS)


def test_inlined_shared_enum_fails(tmp_path: Path) -> None:
    mod = load()
    _seed_common(tmp_path)
    _schema(
        tmp_path,
        "copy.schema.json",
        {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://machineroom.local/schemas/copy.schema.json",
            "type": "object",
            "properties": {"phase": {"type": "string", "enum": ["DEFINE", "IMPLEMENT"]}},
        },
    )
    assert mod.run(tmp_path) == 1
    assert any("repite phase" in error for error in mod.ERRORS)


def test_dangling_ref_fails(tmp_path: Path) -> None:
    mod = load()
    _seed_common(tmp_path)
    _schema(
        tmp_path,
        "broken.schema.json",
        {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://machineroom.local/schemas/broken.schema.json",
            "type": "object",
            "properties": {"phase": {"$ref": f"{COMMON_ID}#/$defs/missing"}},
        },
    )
    assert mod.run(tmp_path) == 1
    assert any("ref" in error and "missing" in error for error in mod.ERRORS)


def test_unused_shared_definition_fails(tmp_path: Path) -> None:
    mod = load()
    _seed_common(tmp_path)
    assert mod.run(tmp_path) == 1
    assert any("definición compartida sin uso" in error for error in mod.ERRORS)


def test_missing_id_fails(tmp_path: Path) -> None:
    mod = load()
    _seed_common(tmp_path)
    _schema(
        tmp_path,
        "anonymous.schema.json",
        {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
        },
    )
    assert mod.run(tmp_path) == 1
    assert any("falta $id" in error for error in mod.ERRORS)


def test_role_set_lives_in_the_plan_schema(tmp_path: Path) -> None:
    mod = load()
    _seed_common(tmp_path)
    _schema(
        tmp_path,
        "plan.schema.json",
        {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://machineroom.local/schemas/plan.schema.json",
            "type": "object",
            "$defs": {"roles": {"enum": ["role-back", "role-clean-code"]}},
        },
    )
    _schema(
        tmp_path,
        "copy.schema.json",
        {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://machineroom.local/schemas/copy.schema.json",
            "type": "object",
            "properties": {"role": {"type": "string", "enum": ["role-clean-code"]}},
        },
    )
    assert mod.run(tmp_path) == 1
    assert any("repite role" in error for error in mod.ERRORS)


def test_unusable_schemas_are_named(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    mod = load()
    assert mod.main(["--root", str(tmp_path)]) == 1
    assert "no hay *.schema.json" in capsys.readouterr().err
    draft = "https://json-schema.org/draft/2020-12/schema"
    _schema(tmp_path, "a.schema.json", {"$schema": "http://json-schema.org/draft-07/schema#", "$id": "urn:a"})
    _schema(tmp_path, "b.schema.json", {"$schema": draft, "$id": "urn:b"})
    folder = tmp_path / "tools" / "contracts" / "schemas"
    (folder / "c.schema.json").write_text("{", encoding="utf-8")
    (folder / "d.schema.json").write_text("[]", encoding="utf-8")
    assert mod.main(["--root", str(tmp_path)]) == 1
    text = capsys.readouterr().err
    for expected in (
        "a.schema.json: $schema distinto de draft 2020-12",
        "c.schema.json: JSONDecodeError",
        "ERROR esquema sin objeto raíz",
        "falta tools/contracts/schemas/common.schema.json",
        "falta la fuente tools/contracts/schemas/plan.schema.json (role)",
    ):
        assert expected in text


def test_shared_definitions_must_exist_and_be_used(tmp_path: Path) -> None:
    mod = load()
    draft = "https://json-schema.org/draft/2020-12/schema"
    _schema(tmp_path, "common.schema.json", {"$schema": draft, "$id": COMMON_ID})
    mod.run(tmp_path)
    assert any("common.schema.json sin $defs" in error for error in mod.ERRORS)
    _schema(
        tmp_path,
        "common.schema.json",
        {"$schema": draft, "$id": COMMON_ID, "$defs": {"a": {"$ref": "#/$defs/b"}, "b": {}}},
    )
    _schema(tmp_path, "x.schema.json", {"$schema": draft, "$id": "urn:x", "allOf": [{"$ref": f"{COMMON_ID}#/$defs/z"}]})
    mod.run(tmp_path)
    assert any("x.schema.json referencia $defs inexistente: z" in error for error in mod.ERRORS)
    assert [error for error in mod.ERRORS if "sin uso" in error] == [
        "FAIL schema_ssot defs: definición compartida sin uso: a"
    ]
