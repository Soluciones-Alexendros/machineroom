"""Registro central de ejecución: carga, validación, consultas y CLI --check."""

from __future__ import annotations

import copy
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from execution import registry  # noqa: E402

READ_OP: dict[str, Any] = {
    "id": "fake_read",
    "effect": "read",
    "dry_run": "yes",
    "idempotency": "yes",
    "approval_required": False,
    "recovery_required": False,
    "description": "fake:read",
}
MUTATE_OP: dict[str, Any] = {
    "id": "fake_mutate",
    "effect": "mutate-host",
    "sandbox": {"profile": "operator-host"},
    "dry_run": "yes",
    "idempotency": "no",
    "approval_required": True,
    "snapshot_required": True,
    "recovery_required": True,
    "timeout_seconds": 600,
    "argv_template": ["run", "{target}", "--mode", "{mode}"],
    "completion_phases": ["VALIDATE"],
    "required_verifications": ["pytest"],
    "description": "fake:mutate",
}


def tool(
    tool_id: str = "fake-tool", skill: str = "fake-skill", ops: list[dict[str, Any]] | None = None
) -> dict[str, Any]:
    return {
        "tool_id": tool_id,
        "skill": skill,
        "entrypoint": f"skills/{skill}/scripts",
        "description": f"Execution tool for {skill}",
        "execution_kind": "script",
        "distribution": "standalone",
        "operations": copy.deepcopy(ops if ops is not None else [READ_OP, MUTATE_OP]),
    }


def document(*tools: dict[str, Any], version: int = 2) -> dict[str, Any]:
    return {
        "schema_version": version,
        "dialect": "machineroom.execution.registry",
        "tools": list(tools) or [tool()],
    }


@pytest.fixture
def fake_registry(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[Any]:
    """Point the registry module at a temporary YAML and isolate its caches."""
    path = tmp_path / "registry.yaml"
    monkeypatch.setattr(registry, "_REGISTRY_PATH", path)
    monkeypatch.setattr(registry, "_CACHE", {"tools": None, "contract_ops": None, "op_specs": None})
    monkeypatch.setattr(registry, "_HANDLERS", {})

    def write(data: Any) -> Path:
        path.write_text(yaml.safe_dump(data, sort_keys=False), encoding="utf-8")
        registry._CACHE.update({"tools": None, "contract_ops": None, "op_specs": None})
        return path

    yield write


def skills_root(root: Path, *names: str) -> Path:
    for name in names:
        (root / "skills" / name).mkdir(parents=True, exist_ok=True)
    return root


def test_paths_point_at_the_versioned_registry_and_schema() -> None:
    assert registry.registry_path() == ROOT / "tools/execution/registry.yaml"
    assert registry.schema_path() == ROOT / "tools/execution/schemas/registry.schema.json"


def test_real_registry_is_valid_against_the_real_catalog() -> None:
    assert registry.check_registry(root=ROOT) == []


def test_load_tools_builds_specs_and_operation_contracts(fake_registry: Any) -> None:
    fake_registry(document())

    tools = registry.load_tools()

    assert list(tools) == ["fake-tool"]
    assert tools["fake-tool"].skill == "fake-skill"
    assert registry.contract_operation_ids() == {"fake_read", "fake_mutate"}
    spec = registry.get_operation("fake_mutate")
    assert (spec.effect, spec.require_approval, spec.require_snapshot, spec.timeout) == ("mutate-host", True, True, 600)
    assert spec.recovery_required is True
    assert spec.sandbox_profile == "operator-host"
    assert spec.completion_phases == ("VALIDATE",)
    assert spec.required_verifications == ("pytest",)


def test_read_operation_defaults(fake_registry: Any) -> None:
    fake_registry(document())

    spec = registry.get_operation("fake_read")

    assert (spec.require_approval, spec.require_snapshot, spec.timeout, spec.argv_template) == (False, False, 60, None)
    assert spec.sandbox_profile is None


def test_load_tools_is_cached_until_forced(fake_registry: Any) -> None:
    fake_registry(document())
    first = registry.load_tools()
    registry._REGISTRY_PATH.write_text("not: [valid", encoding="utf-8")

    assert registry.load_tools() is first
    with pytest.raises(yaml.YAMLError):
        registry.load_tools(force=True)


def test_root_must_be_a_mapping(fake_registry: Any) -> None:
    fake_registry(["not", "a", "mapping"])

    with pytest.raises(ValueError, match="root must be a mapping"):
        registry.load_tools()


def test_schema_violation_is_reported(fake_registry: Any) -> None:
    fake_registry({"schema_version": 2, "dialect": "machineroom.execution.registry"})

    with pytest.raises(ValueError, match="schema: 'tools' is a required property"):
        registry.load_tools()


def test_duplicate_tool_id_is_rejected(fake_registry: Any) -> None:
    fake_registry(document(tool(ops=[READ_OP]), tool(skill="other", ops=[{**READ_OP, "id": "other_read"}])))

    with pytest.raises(ValueError, match="duplicate tool_id: fake-tool"):
        registry.load_tools()


def test_duplicate_operation_id_across_tools_is_rejected(fake_registry: Any) -> None:
    fake_registry(document(tool(ops=[READ_OP]), tool(tool_id="other-tool", skill="other", ops=[READ_OP])))

    with pytest.raises(ValueError, match="duplicate operation id across registry: fake_read"):
        registry.load_tools()


def test_v2_mutating_operation_without_sandbox_is_rejected(fake_registry: Any) -> None:
    unsandboxed = {key: value for key, value in MUTATE_OP.items() if key != "sandbox"}
    fake_registry(document(tool(ops=[unsandboxed])))

    with pytest.raises(ValueError, match="missing sandbox profile for operation: fake_mutate"):
        registry.load_tools()


def test_v1_registry_loads_with_deprecation_warning(fake_registry: Any) -> None:
    unsandboxed = {key: value for key, value in MUTATE_OP.items() if key != "sandbox"}
    fake_registry(document(tool(ops=[unsandboxed]), version=1))

    with pytest.warns(DeprecationWarning, match="lacks native sandbox profiles"):
        tools = registry.load_tools()

    assert registry.get_operation("fake_mutate").sandbox_profile is None
    assert "fake-tool" in tools


def test_get_tool_and_known_ids(fake_registry: Any) -> None:
    fake_registry(document())

    assert registry.get_tool("fake-tool").entrypoint == "skills/fake-skill/scripts"
    assert registry.known_tool_ids() == {"fake-tool"}
    assert registry.known_operation_ids() == {"fake_read", "fake_mutate"}
    with pytest.raises(KeyError, match="unknown tool_id: nope"):
        registry.get_tool("nope")
    with pytest.raises(KeyError, match="unknown operation: nope"):
        registry.get_operation("nope")


def test_get_tool_for_skill(fake_registry: Any) -> None:
    fake_registry(document())

    tool_spec = registry.get_tool_for_skill("fake-skill")
    assert tool_spec is not None
    assert tool_spec.tool_id == "fake-tool"
    assert registry.get_tool_for_skill("absent") is None


def test_execution_contract_for_skill_drops_sandbox(fake_registry: Any) -> None:
    fake_registry(document())

    contract = registry.load_execution_contract_for_skill("fake-skill")

    assert contract["schema_version"] == 1
    assert contract["dialect"] == "machineroom.execution"
    assert contract["skill"] == "fake-skill"
    assert [op["id"] for op in contract["operations"]] == ["fake_read", "fake_mutate"]
    assert all("sandbox" not in op for op in contract["operations"])
    with pytest.raises(KeyError, match="no registry entry for skill: absent"):
        registry.load_execution_contract_for_skill("absent")


def test_register_handler_only_for_known_operations(fake_registry: Any) -> None:
    fake_registry(document())

    def handler() -> None:
        return None

    registry.register_handler("fake_read", handler)

    assert registry.get_handler("fake_read") is handler
    assert registry.get_handler("fake_mutate") is None
    with pytest.raises(KeyError, match="unknown operation: nope"):
        registry.register_handler("nope", handler)


def test_resolve_argv_fills_placeholders_and_never_free_form(fake_registry: Any) -> None:
    fake_registry(document())

    mutate = registry.get_operation("fake_mutate")

    assert registry.resolve_argv(mutate, {"target": "/srv", "mode": 2}) == ["run", "/srv", "--mode", "2"]
    assert registry.resolve_argv(mutate, {}) == ["run", "", "--mode", ""]
    assert registry.resolve_argv(registry.get_operation("fake_read"), {"target": "x"}) == []


def test_check_registry_clean(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry(document())

    assert registry.check_registry(root=skills_root(tmp_path, "fake-skill")) == []


def test_check_registry_reports_catalog_drift(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry(
        document(
            tool(ops=[READ_OP]),
            tool(tool_id="ghost", skill="ghost-skill", ops=[{**READ_OP, "id": "ghost_read"}]),
            tool(tool_id="twin", skill="fake-skill", ops=[{**READ_OP, "id": "twin_read"}]),
        )
    )
    root = skills_root(tmp_path, "fake-skill", "legacy")
    (root / "skills/fake-skill/execution.yaml").write_text("{}", encoding="utf-8")
    (root / "skills/legacy/execution.yaml").write_text("{}", encoding="utf-8")

    errors = registry.check_registry(root=root)

    assert sorted(errors) == sorted(
        [
            "forbidden skills execution.yaml: skills/fake-skill/execution.yaml",
            "forbidden skills execution.yaml: skills/legacy/execution.yaml",
            "tool fake-tool: skill still has execution.yaml",
            "tool ghost: skill 'ghost-skill' not in skills/",
            "duplicate skill in registry: fake-skill",
            "tool twin: skill still has execution.yaml",
        ]
    )


def test_check_registry_without_skills_dir_flags_every_tool(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry(document())

    assert registry.check_registry(root=tmp_path) == ["tool fake-tool: skill 'fake-skill' not in skills/"]


def test_check_registry_flags_handler_missing_from_registry(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry(document())
    registry._HANDLERS["orphan_op"] = lambda: None

    assert registry.check_registry(root=skills_root(tmp_path, "fake-skill")) == [
        "registered handler orphan_op: missing from registry"
    ]


def test_check_registry_reports_unreadable_registry(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry(document())
    registry._REGISTRY_PATH.unlink()

    errors = registry.check_registry(root=tmp_path)

    assert len(errors) == 1
    assert errors[0].startswith("registry load: ")


def test_check_registry_reports_schema_and_load_errors(fake_registry: Any, tmp_path: Path) -> None:
    fake_registry({"schema_version": 2, "dialect": "machineroom.execution.registry"})

    errors = registry.check_registry(root=tmp_path)

    assert errors == ["schema: 'tools' is a required property", "schema: 'tools' is a required property"]


def test_main_without_check_prints_help_and_exits_2(capsys: pytest.CaptureFixture[str]) -> None:
    assert registry.main([]) == 2
    assert "--check" in capsys.readouterr().out


def test_main_check_ok(fake_registry: Any, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    fake_registry(document())

    assert registry.main(["--check", "--root", str(skills_root(tmp_path, "fake-skill"))]) == 0
    assert capsys.readouterr().out.strip() == "REGISTRY: OK (1 tools, 2 contract ops)"


def test_main_check_fail_lists_errors(fake_registry: Any, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    fake_registry(document())

    assert registry.main(["--check", "--root", str(tmp_path)]) == 1
    out = capsys.readouterr().out
    assert "FAIL tool fake-tool: skill 'fake-skill' not in skills/" in out
    assert "REGISTRY: FAIL (1 errors)" in out
