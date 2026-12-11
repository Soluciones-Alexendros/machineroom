#!/usr/bin/env python3
"""One definition per schema concept: shared ``$defs`` instead of copies.

Checks, in order:

1. Every tracked ``*.schema.json`` loads, declares draft 2020-12 and has an
   ``$id``.
2. Every ``$ref`` resolves through the registry built from those ``$id``s, so a
   renamed or removed definition fails instead of silently disabling a rule.
3. Every shared definition of ``tools/contracts/schemas/common.schema.json`` is
   referenced at least once (no dead definition), and every reference to it
   names an existing ``$defs`` entry.
4. A shared literal (phase name, effect, tri-state, slug/digest/operation-id
   pattern, execution kind, distribution, role) appears only in its owner file.

Exit codes: 0 clean, 1 findings, 2 usage.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from referencing import Registry, Resource
from referencing.exceptions import Unresolvable
from referencing.jsonschema import DRAFT202012

ROOT = Path(__file__).resolve().parents[2]
COMMON_OWNER = "tools/contracts/schemas/common.schema.json"
ROLE_OWNER = "tools/contracts/schemas/plan.schema.json"
SKIP_DIRS = frozenset({".git", "node_modules", ".venv", "venv", "target", "__pycache__", ".pytest_cache"})


@dataclass(frozen=True)
class SharedLiteral:
    """A concept that must be spelled in exactly one schema file."""

    name: str
    owner: str
    marker: str


SHARED_LITERALS = (
    SharedLiteral("phase", COMMON_OWNER, '"IMPLEMENT"'),
    SharedLiteral("effect", COMMON_OWNER, '"mutate-host"'),
    SharedLiteral("tri-state", COMMON_OWNER, '"unknown"'),
    SharedLiteral("slug", COMMON_OWNER, "^[a-z0-9]+(?:-[a-z0-9]+)*$"),
    SharedLiteral("sha256", COMMON_OWNER, "^[0-9a-fA-F]{64}$"),
    SharedLiteral("operation-id", COMMON_OWNER, "^[a-z0-9_]+$"),
    SharedLiteral("execution-kind", COMMON_OWNER, '"orchestrator"'),
    SharedLiteral("distribution", COMMON_OWNER, '"workspace-required"'),
    SharedLiteral("role", ROLE_OWNER, '"role-clean-code"'),
)

ERRORS: list[str] = []


def schema_files(root: Path) -> list[Path]:
    """Every schema file under the root, history and caches excluded."""
    return sorted(
        path
        for path in root.rglob("*.schema.json")
        if path.is_file() and not any(part in SKIP_DIRS for part in path.relative_to(root).parts)
    )


def _relative(root: Path, path: Path) -> str:
    return path.relative_to(root).as_posix()


def _load(path: Path) -> dict[str, Any] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        ERRORS.append(f"ERROR esquema ilegible {path}: {type(exc).__name__}")
        return None
    if not isinstance(data, dict):
        ERRORS.append(f"ERROR esquema sin objeto raíz {path}")
        return None
    return data


def _iter_refs(node: Any) -> list[str]:
    refs: list[str] = []
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "$ref" and isinstance(value, str):
                refs.append(value)
            else:
                refs.extend(_iter_refs(value))
    elif isinstance(node, list):
        for value in node:
            refs.extend(_iter_refs(value))
    return refs


def check_headers(root: Path, files: list[Path]) -> dict[Path, dict[str, Any]]:
    """All schemas are draft 2020-12 with a stable ``$id``."""
    documents: dict[Path, dict[str, Any]] = {}
    for path in files:
        data = _load(path)
        if data is None:
            continue
        documents[path] = data
        rel = _relative(root, path)
        if data.get("$schema") != "https://json-schema.org/draft/2020-12/schema":
            ERRORS.append(f"FAIL schema_ssot header: {rel}: $schema distinto de draft 2020-12")
        ident = data.get("$id")
        if not isinstance(ident, str) or not ident:
            ERRORS.append(f"FAIL schema_ssot header: {rel}: falta $id")
    return documents


def _registry(root: Path, documents: dict[Path, dict[str, Any]]) -> Registry:
    resources = []
    for path, data in documents.items():
        uri = data.get("$id")
        base = uri if isinstance(uri, str) and uri else (root / path).as_uri()
        resources.append((base, Resource.from_contents(data, default_specification=DRAFT202012)))
    return Registry().with_resources(resources)


def check_refs(root: Path, documents: dict[Path, dict[str, Any]]) -> None:
    """No dangling ``$ref``: a bad rename must not silently disable validation."""
    registry = _registry(root, documents)
    for path, data in documents.items():
        rel = _relative(root, path)
        ident = data.get("$id")
        resolver = registry.resolver(base_uri=ident if isinstance(ident, str) else (root / path).as_uri())
        for ref in _iter_refs(data):
            try:
                resolver.lookup(ref)
            except Unresolvable as exc:
                ERRORS.append(f"FAIL schema_ssot ref: {rel}: {ref} ({type(exc).__name__})")


def _common_path(root: Path) -> Path:
    return root / COMMON_OWNER


def check_common_defs(root: Path, documents: dict[Path, dict[str, Any]]) -> None:
    """Shared definitions are all used, and every shared reference exists."""
    common = documents.get(_common_path(root))
    if common is None:
        ERRORS.append(f"FAIL schema_ssot defs: falta {COMMON_OWNER}")
        return
    defs = common.get("$defs")
    if not isinstance(defs, dict) or not defs:
        ERRORS.append(f"FAIL schema_ssot defs: {COMMON_OWNER} sin $defs")
        return
    common_uri = str(common.get("$id", ""))
    used: set[str] = set()
    for path, data in documents.items():
        for ref in _iter_refs(data):
            prefix = f"{common_uri}#/$defs/"
            if ref.startswith(prefix):
                name = ref[len(prefix) :]
            elif path == _common_path(root) and ref.startswith("#/$defs/"):
                name = ref.removeprefix("#/$defs/")
            else:
                continue
            used.add(name)
            if name not in defs:
                ERRORS.append(
                    f"FAIL schema_ssot defs: {_relative(root, path)} referencia $defs inexistente: {name}"
                )
    for name in sorted(set(defs) - used):
        ERRORS.append(f"FAIL schema_ssot defs: definición compartida sin uso: {name}")


def check_shared_literals(root: Path, documents: dict[Path, dict[str, Any]]) -> None:
    """A shared literal lives in its owner file and nowhere else."""
    for literal in SHARED_LITERALS:
        if not (root / literal.owner).is_file():
            ERRORS.append(f"FAIL schema_ssot literal: falta la fuente {literal.owner} ({literal.name})")
            continue
        for path, data in documents.items():
            rel = _relative(root, path)
            if rel == literal.owner:
                continue
            if literal.marker in json.dumps(data, ensure_ascii=False):
                ERRORS.append(
                    f"FAIL schema_ssot literal: {rel} repite {literal.name} "
                    f"(fuente única: {literal.owner})"
                )


def run(root: Path) -> int:
    ERRORS.clear()
    files = schema_files(root)
    if not files:
        ERRORS.append("FAIL schema_ssot files: no hay *.schema.json bajo la raíz")
    documents = check_headers(root, files)
    if documents:
        check_refs(root, documents)
        check_common_defs(root, documents)
        check_shared_literals(root, documents)
    for error in ERRORS:
        print(error, file=sys.stderr)
    if ERRORS:
        print(f"SCHEMA SSOT: FAIL ({len(ERRORS)})", file=sys.stderr)
        return 1
    print(f"schema SSOT OK ({len(files)} schemas, {len(SHARED_LITERALS)} shared concepts)")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="One definition per schema concept")
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args(argv)
    return run(args.root.resolve())


if __name__ == "__main__":
    raise SystemExit(main())
