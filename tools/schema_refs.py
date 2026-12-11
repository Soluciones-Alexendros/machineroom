"""Resolve the shared JSON Schema definitions used by the execution contracts.

Every concept (phase, effect, slug, digest, operation…) is defined once in
``tools/contracts/schemas/common.schema.json`` and referenced with ``$ref`` from
the other schemas. This module builds the ``referencing`` registry that makes
those cross-file references resolve, so validators never inline a copy.
"""

from __future__ import annotations

import functools
import json
from collections.abc import Iterable
from pathlib import Path
from typing import Any

import jsonschema
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

TOOLS_DIR = Path(__file__).resolve().parent
CONTRACTS_SCHEMA_DIR = TOOLS_DIR / "contracts" / "schemas"
EXECUTION_SCHEMA_DIR = TOOLS_DIR / "execution" / "schemas"
COMMON_SCHEMA = CONTRACTS_SCHEMA_DIR / "common.schema.json"
COMMON_URI = "https://machineroom.local/schemas/common.schema.json"
SCHEMA_GLOBS = ("contracts/schemas/*.schema.json", "execution/schemas/*.schema.json")


def load_schema(path: Path) -> dict[str, Any]:
    """Read one schema file as a mapping."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"schema must be a mapping: {path}")
    return data


@functools.lru_cache(maxsize=1)
def common_defs() -> dict[str, dict[str, Any]]:
    """``$defs`` of the shared schema: the Python side derives from here."""
    defs = load_schema(COMMON_SCHEMA).get("$defs")
    if not isinstance(defs, dict):
        raise ValueError(f"common schema has no $defs: {COMMON_SCHEMA}")
    return defs


def enum_values(definition: str) -> frozenset[str]:
    """Closed set of one shared definition (e.g. ``effect``, ``phase``)."""
    values = common_defs()[definition].get("enum")
    if not isinstance(values, list):
        raise ValueError(f"shared definition {definition!r} has no enum")
    return frozenset(str(value) for value in values)


def pattern(definition: str) -> str:
    """Regular expression of one shared definition (e.g. ``slug``)."""
    value = common_defs()[definition].get("pattern")
    if not isinstance(value, str):
        raise ValueError(f"shared definition {definition!r} has no pattern")
    return value


def schema_files() -> list[Path]:
    """Every schema file that participates in cross-file ``$ref`` resolution."""
    files: list[Path] = sorted(COMMON_SCHEMA.parent.glob("*.schema.json"))
    if EXECUTION_SCHEMA_DIR.is_dir():
        files.extend(sorted(EXECUTION_SCHEMA_DIR.glob("*.schema.json")))
    return files


def schema_uri(path: Path) -> str:
    """The ``$id`` of a schema file, or its file URI when the file has none."""
    data = load_schema(path)
    uri = data.get("$id")
    return uri if isinstance(uri, str) and uri else Path(path).as_uri()


def build_registry(paths: Iterable[Path] | None = None) -> Registry:
    """Registry exposing every schema by ``$id`` so absolute ``$ref`` resolves."""
    selected = list(paths) if paths is not None else schema_files()
    resources: list[tuple[str, Resource[Any]]] = []
    for path in selected:
        contents = load_schema(path)
        resources.append((schema_uri(path), Resource.from_contents(contents, default_specification=DRAFT202012)))
    return Registry().with_resources(resources)


@functools.lru_cache(maxsize=8)
def cached_registry() -> Registry:
    """Default registry over the repository schemas (built once per process)."""
    return build_registry()


def validator(schema_path: Path, registry: Registry | None = None) -> jsonschema.Draft202012Validator:
    """Validator for one schema file with cross-file references enabled."""
    return jsonschema.Draft202012Validator(
        load_schema(schema_path),
        registry=registry if registry is not None else cached_registry(),
    )


def validate(instance: Any, schema_path: Path, registry: Registry | None = None) -> None:
    """Validate ``instance``; raises ``jsonschema.ValidationError`` on failure."""
    validator(schema_path, registry).validate(instance)
