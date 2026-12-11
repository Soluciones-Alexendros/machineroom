"""Shared schema definitions ($ref) and Python-side derivation."""

from __future__ import annotations

import sys
from pathlib import Path

import jsonschema
import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from contracts.loader import DISTRIBUTIONS, EFFECTS, KINDS, TRI, validate_contract  # noqa: E402
from schema_refs import COMMON_SCHEMA, enum_values, load_schema, schema_files, validate  # noqa: E402

EXECUTION_SCHEMA = ROOT / "tools" / "contracts" / "schemas" / "execution.schema.json"
PLAN_SCHEMA = ROOT / "tools" / "contracts" / "schemas" / "plan.schema.json"
REGISTRY_SCHEMA = ROOT / "tools" / "execution" / "schemas" / "registry.schema.json"
VERIFIED_SCHEMA = ROOT / "tools" / "contracts" / "schemas" / "verified-execution.schema.json"


def _execution(**operation: object) -> dict[str, object]:
    return {
        "schema_version": 1,
        "skill": "role-linux",
        "execution_kind": "script",
        "distribution": "standalone",
        "operations": [{"id": "audit", "effect": "read", "dry_run": "yes", "idempotency": "yes", **operation}],
    }


def test_every_schema_is_meta_valid() -> None:
    for path in schema_files():
        jsonschema.Draft202012Validator.check_schema(load_schema(path))


def test_shared_definitions_are_referenced() -> None:
    common = load_schema(COMMON_SCHEMA)
    assert common["$id"].endswith("/common.schema.json")
    assert "phase" in common["$defs"]
    text = EXECUTION_SCHEMA.read_text(encoding="utf-8")
    assert "common.schema.json#/$defs/operation" in text
    assert "common.schema.json#/$defs/slug" in text


def test_execution_operation_rejects_unknown_property() -> None:
    validate(_execution(), EXECUTION_SCHEMA)
    with pytest.raises(jsonschema.ValidationError):
        validate(_execution(argv=["ls"]), EXECUTION_SCHEMA)


def test_execution_operation_rejects_invalid_phase() -> None:
    with pytest.raises(jsonschema.ValidationError):
        validate(_execution(completion_phases=["DEPLOY"]), EXECUTION_SCHEMA)


def test_contract_validation_uses_shared_definitions() -> None:
    valid = _execution()
    valid["dialect"] = "machineroom.execution"
    assert validate_contract(valid, skill_dir="role-linux") == []
    invalid = _execution(effect="sudo")
    errors = validate_contract(invalid, skill_dir="role-linux")
    assert any("effect" in error or "sudo" in error for error in errors)


def test_plan_rejects_invalid_phase() -> None:
    plan = {
        "schema_version": 1,
        "plan_id": "fixture",
        "base_revision": "0" * 40,
        "tasks": [
            {
                "id": "t1",
                "phase": "DEPLOY",
                "operation": "do_it",
                "roles": ["role-back"],
                "depends_on": [],
                "read_scope": ["."],
                "write_scope": ["src/"],
                "artifacts": ["patch"],
                "acceptance": ["ok"],
                "verification": ["pytest"],
                "on_failure": "stop",
            }
        ],
    }
    with pytest.raises(jsonschema.ValidationError):
        validate(plan, PLAN_SCHEMA)


def test_registry_operation_accepts_sandbox_and_rejects_unknown_keys() -> None:
    registry = {
        "schema_version": 2,
        "dialect": "machineroom.execution.registry",
        "tools": [
            {
                "tool_id": "role-linux",
                "skill": "role-linux",
                "entrypoint": "scripts/audit.sh",
                "description": "audit",
                "execution_kind": "script",
                "distribution": "standalone",
                "operations": [
                    {"id": "audit", "effect": "read", "dry_run": "yes", "idempotency": "yes"},
                    {
                        "id": "artifact",
                        "effect": "write-workspace",
                        "dry_run": "yes",
                        "idempotency": "yes",
                        "sandbox": {
                            "profile": "workspace-artifact",
                            "worktree_access": "write",
                            "network": False,
                            "env": [],
                            "tasks_max": 32,
                            "memory_mib": 64,
                            "cpu_percent": 10,
                            "timeout_seconds": 20,
                            "output": {"directory": ".machineroom/runs", "extension": ".json"},
                        },
                    },
                ],
            }
        ],
    }
    validate(registry, REGISTRY_SCHEMA)
    registry["tools"][0]["operations"][0]["argv"] = []  # type: ignore[index]
    with pytest.raises(jsonschema.ValidationError):
        validate(registry, REGISTRY_SCHEMA)


def test_verified_execution_uses_shared_digest_and_phase() -> None:
    evidence = {
        "schema_version": 1,
        "run_id": "00000000-0000-4000-8000-000000000000",
        "operation_id": "audit",
        "outcome": "succeeded",
        "plan_digest": "a" * 64,
        "input_digest": "b" * 64,
        "output_digest": "c" * 64,
        "phase": "VALIDATE",
        "skill": "role-linux",
        "target": "repo",
        "plan_id": "fixture",
        "task_id": "t1",
        "artifacts": [],
        "verifications": [],
    }
    validate(evidence, VERIFIED_SCHEMA)
    broken = dict(evidence, output_digest="not-a-digest")
    with pytest.raises(jsonschema.ValidationError):
        validate(broken, VERIFIED_SCHEMA)


def test_python_sets_derive_from_the_shared_schema() -> None:
    assert set(enum_values("effect")) == EFFECTS
    assert set(enum_values("execution_kind")) == KINDS
    assert set(enum_values("distribution")) == DISTRIBUTIONS
    assert set(enum_values("tri_state")) == TRI
