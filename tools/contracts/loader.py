"""Load and semantically validate execution contracts from the central registry."""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

try:
    import yaml
except ImportError as exc:  # pragma: no cover
    raise SystemExit("PyYAML required") from exc

try:
    import jsonschema
except ImportError as exc:  # pragma: no cover
    raise SystemExit("jsonschema required: uv sync --frozen") from exc

from schema_refs import enum_values, pattern  # noqa: E402
from schema_refs import validate as validate_schema

DIALECT = "machineroom.execution"
# Pre-8.0 plans and fixtures keep the old dialect; accepted read-only (D3/H2).
LEGACY_DIALECTS = ("autoworkspace.execution",)
MAX_SCHEMA_BYTES = 200_000
SHA256_HEX_LEN = 64
SCHEMA_VERSION = 1
NAME_RE = re.compile(pattern("slug"))
EFFECTS = set(enum_values("effect"))
KINDS = set(enum_values("execution_kind"))
DISTRIBUTIONS = set(enum_values("distribution"))
TRI = set(enum_values("tri_state"))
CRITICAL_KEYS = {
    "schema_version",
    "skill",
    "execution_kind",
    "distribution",
    "operations",
}

_SCHEMA_PATH = Path(__file__).resolve().parent / "schemas" / "execution.schema.json"

from structured_failure import StructuredFailure  # noqa: E402


class ContractError(StructuredFailure):
    """Structured contract failure: component + function + detail."""

    def __init__(self, detail: str) -> None:
        super().__init__("contracts", "load", detail)


def _reject_duplicate_keys(loader: yaml.SafeLoader, node: yaml.nodes.MappingNode) -> dict[str, object]:
    mapping: dict[Any, object] = {}
    for key_node, value_node in node.value:
        key = loader.construct_object(key_node, deep=False)
        if not isinstance(key, str | int | float | bool | None):
            raise ContractError(f"invalid YAML: unsupported key {key!r}")
        if key in mapping:
            raise ContractError(f"duplicate YAML key: {key!r}")
        mapping[key] = loader.construct_object(value_node, deep=True)
    return mapping


class StrictLoader(yaml.SafeLoader):  # type: ignore[misc]  # PyYAML no publica stubs
    pass


StrictLoader.add_constructor(
    yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG,
    _reject_duplicate_keys,
)


def load_yaml(path: Path) -> dict[str, Any]:
    text = path.read_text(encoding="utf-8")
    if len(text) > MAX_SCHEMA_BYTES:
        raise ContractError(f"{path}: contract too large")
    try:
        data = yaml.load(text, Loader=StrictLoader)
    except yaml.YAMLError as exc:
        raise ContractError(f"{path}: invalid YAML: {exc}") from exc
    if not isinstance(data, dict):
        raise ContractError(f"{path}: root must be a mapping")
    return data


KNOWN_FIELDS = {
    "schema_version",
    "dialect",
    "skill",
    "skill_version",
    "execution_kind",
    "distribution",
    "shared_dependencies",
    "system_requirements",
    "operations",
    "handoffs",
    "normative_sources",
    "automation_limits",
}


def _frontmatter_text(text: str) -> str | None:
    if not text.startswith("---"):
        return None
    end = text.find("\n---", 4)
    return None if end == -1 else text[4:end]


def _skill_md_version(skill_path: Path) -> str | None:
    skill_md = skill_path / "SKILL.md"
    if not skill_md.is_file():
        return None
    front = _frontmatter_text(skill_md.read_text(encoding="utf-8"))
    if front is None:
        return None
    try:
        fm = yaml.safe_load(front)
    except yaml.YAMLError:
        return None
    if not isinstance(fm, dict):
        return None
    meta = fm.get("metadata") or {}
    version = meta.get("version") if isinstance(meta, dict) else None
    if isinstance(version, str) and version.strip():
        return version.strip().strip('"')
    return None


def _check_schema(data: dict[str, Any], errors: list[str]) -> None:
    try:
        validate_schema(data, _SCHEMA_PATH)
    except jsonschema.ValidationError as exc:
        errors.append(f"schema: {exc.message}")


def _check_critical_fields(data: dict[str, Any], errors: list[str]) -> None:
    for key in CRITICAL_KEYS:
        if key not in data:
            errors.append(f"missing critical key: {key}")
    unknown_critical = [k for k in data if k not in KNOWN_FIELDS]
    if unknown_critical:
        errors.append(f"unknown fields (reject critical unknown): {unknown_critical}")
    if data.get("schema_version") != SCHEMA_VERSION:
        errors.append(f"unsupported schema_version: {data.get('schema_version')}")
    dialect = data.get("dialect", DIALECT)
    if dialect != DIALECT and dialect not in LEGACY_DIALECTS:
        errors.append(f"unsupported dialect: {dialect}")


def _one_of(value: object, allowed: set[str]) -> bool:
    return isinstance(value, str) and value in allowed


def _check_identity(data: dict[str, Any], skill_dir: str, errors: list[str]) -> None:
    skill = data.get("skill")
    if not isinstance(skill, str) or not NAME_RE.match(skill):
        errors.append("skill id invalid")
    elif skill != skill_dir:
        errors.append(f"skill {skill!r} != directory {skill_dir!r}")
    if not _one_of(data.get("execution_kind"), KINDS):
        errors.append("execution_kind invalid")
    if not _one_of(data.get("distribution"), DISTRIBUTIONS):
        errors.append("distribution invalid")


def _check_skill_version(data: dict[str, Any], skill_path: Path | None, errors: list[str]) -> None:
    if skill_path is None or not data.get("skill_version"):
        return
    md_ver = _skill_md_version(skill_path)
    if md_ver and md_ver != str(data["skill_version"]):
        errors.append(f"skill_version {data['skill_version']!r} != SKILL.md metadata.version {md_ver!r}")


def _check_operations(data: dict[str, Any], errors: list[str]) -> None:
    ops = data.get("operations")
    if not isinstance(ops, list) or not ops:
        errors.append("operations must be a non-empty list")
        return
    seen: set[str] = set()
    for op in ops:
        if not isinstance(op, dict):
            errors.append("operation must be mapping")
            continue
        oid = op.get("id")
        if not isinstance(oid, str):
            errors.append(f"operation id must be a string: {oid!r}")
        elif oid in seen:
            errors.append(f"duplicate operation id: {oid}")
        else:
            seen.add(oid)
        if not _one_of(op.get("effect"), EFFECTS):
            errors.append(f"operation {oid}: bad effect")
        if not _one_of(op.get("dry_run"), TRI):
            errors.append(f"operation {oid}: dry_run must be yes|no|unknown")
        if not _one_of(op.get("idempotency"), TRI):
            errors.append(f"operation {oid}: idempotency must be yes|no|unknown")


def _check_handoffs(
    data: dict[str, Any],
    catalog_skills: set[str] | None,
    errors: list[str],
) -> None:
    for h in data.get("handoffs") or []:
        if not isinstance(h, dict) or "skill" not in h:
            errors.append("handoff missing skill")
            continue
        hs = str(h["skill"])
        if not NAME_RE.match(hs):
            errors.append(f"handoff skill invalid: {hs}")
        elif catalog_skills is not None and hs not in catalog_skills:
            errors.append(f"handoff skill does not exist: {hs}")


def validate_contract(
    data: dict[str, Any],
    *,
    skill_dir: str,
    skill_path: Path | None = None,
    catalog_skills: set[str] | None = None,
) -> list[str]:
    errors: list[str] = []
    _check_schema(data, errors)
    _check_critical_fields(data, errors)
    _check_identity(data, skill_dir, errors)
    _check_skill_version(data, skill_path, errors)
    _check_operations(data, errors)
    _check_handoffs(data, catalog_skills, errors)
    return errors


def load_execution_contract(
    skill_path: Path,
    *,
    catalog_skills: set[str] | None = None,
) -> dict[str, Any]:
    """Load contract for a skill from tools/execution/registry.yaml."""
    tools_dir = Path(__file__).resolve().parent.parent
    from _bootstrap import ensure_on_path  # noqa: PLC0415

    ensure_on_path(tools_dir)
    from execution.registry import get_tool_for_skill  # noqa: PLC0415

    skill = skill_path.name
    tool = get_tool_for_skill(skill)
    if tool is None:
        raise ContractError(f"no registry entry for skill {skill}")
    shaped: dict[str, Any] = {
        "schema_version": 1,
        "dialect": DIALECT,
        "skill": tool.skill,
        "execution_kind": tool.execution_kind,
        "distribution": tool.distribution,
        "shared_dependencies": list(tool.raw.get("shared_dependencies") or []),
        "system_requirements": dict(tool.raw.get("system_requirements") or {}),
        "operations": [{key: value for key, value in op.items() if key != "sandbox"} for op in tool.operations],
    }
    md_ver = _skill_md_version(skill_path)
    if md_ver:
        shaped["skill_version"] = md_ver
    if tool.raw.get("handoffs"):
        shaped["handoffs"] = tool.raw["handoffs"]
    if tool.raw.get("automation_limits"):
        shaped["automation_limits"] = tool.raw["automation_limits"]
    if tool.raw.get("normative_sources"):
        shaped["normative_sources"] = tool.raw["normative_sources"]
    errs = validate_contract(
        shaped,
        skill_dir=skill,
        skill_path=skill_path,
        catalog_skills=catalog_skills,
    )
    if errs:
        raise ContractError("; ".join(errs))
    return shaped
