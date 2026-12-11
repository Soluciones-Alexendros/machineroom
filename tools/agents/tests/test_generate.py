"""Tests del generador único de perfiles de agente (M9 / #168)."""

from __future__ import annotations

import importlib.util
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
GENERATE_PATH = REPO_ROOT / "tools" / "agents" / "generate.py"
VALIDATE_PATH = REPO_ROOT / "tools" / "validate" / "agents.py"
PROFILES = ("orchestrator", "reviewer", "programmer", "planner", "verifier", "worker")
SKILLS = (
    "plan-specification",
    "plan-spec-driven",
    "plan-testing",
    "project-status",
    "project-machineroom",
    "project-architecture",
    "project-definition-of-done",
    "role-back",
    "role-front",
    "role-linux",
    "role-clean-code",
)


def _load(path: Path, name: str) -> Any:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


@pytest.fixture(scope="module")
def generate() -> Any:
    return _load(GENERATE_PATH, "mr_agents_generate_test")


@pytest.fixture(scope="module")
def validate() -> Any:
    return _load(VALIDATE_PATH, "mr_agents_validate_test")


@pytest.fixture()
def root(tmp_path: Path) -> Path:
    shutil.copytree(REPO_ROOT / "agents", tmp_path / "agents")
    (tmp_path / "agents" / "README.md").unlink()
    for skill in SKILLS:
        (tmp_path / "skills" / skill).mkdir(parents=True)
        (tmp_path / "skills" / skill / "SKILL.md").write_text(f"---\nname: {skill}\n---\n", encoding="utf-8")
    return tmp_path


def _profile(root: Path, name: str) -> dict[str, Any]:
    data = yaml.safe_load((root / "agents" / f"{name}.yaml").read_text(encoding="utf-8"))
    assert isinstance(data, dict)
    return data


def _write_profile(root: Path, name: str, data: dict[str, Any]) -> None:
    (root / "agents" / f"{name}.yaml").write_text(yaml.safe_dump(data, sort_keys=False), encoding="utf-8")


def test_generates_six_profiles_and_is_idempotent(root: Path, generate: Any) -> None:
    changed = generate.generate(root)
    assert sorted(Path(item).name for item in changed) == sorted(f"mr-{name}.md" for name in PROFILES)
    outputs = {path.name: path for path in (root / ".cursor" / "agents").glob("*.md")}
    assert len(outputs) == 6
    first_bytes = {name: path.read_bytes() for name, path in outputs.items()}
    assert generate.generate(root) == []
    for name, content in first_bytes.items():
        assert outputs[name].read_bytes() == content
    assert generate.render(_profile(root, "planner")) == generate.render(_profile(root, "planner"))


def test_read_only_profiles_render_without_write_scope(root: Path, generate: Any) -> None:
    generate.generate(root)
    for name in ("orchestrator", "reviewer", "planner", "verifier"):
        text = (root / ".cursor" / "agents" / f"mr-{name}.md").read_text(encoding="utf-8")
        assert "readonly: true" in text
        assert "write_scope: (none — read-only profile)" in text
    for name in ("programmer", "worker"):
        text = (root / ".cursor" / "agents" / f"mr-{name}.md").read_text(encoding="utf-8")
        assert "readonly: false" in text


def test_registry_and_generated_agents_are_valid(root: Path, generate: Any, validate: Any) -> None:
    generate.generate(root)
    assert validate.run(root) == 0


def test_check_reports_drift_without_writing(root: Path, generate: Any, validate: Any) -> None:
    generate.generate(root)
    target = root / ".cursor" / "agents" / "mr-verifier.md"
    target.write_text(target.read_text(encoding="utf-8") + "\nstale\n", encoding="utf-8")
    assert generate.generate(root, check=True) == [str(target.relative_to(root))]
    assert validate.run(root) == 1
    assert any("deriva" in error for error in validate.ERRORS)


def test_reviewer_cannot_gain_write_scope(root: Path, generate: Any, validate: Any) -> None:
    data = _profile(root, "reviewer")
    data["write_scope"] = ["src/**"]
    _write_profile(root, "reviewer", data)
    generate.generate(root)
    assert validate.run(root) == 1
    assert any("reviewer debe tener write_scope vacío" in error for error in validate.ERRORS)


def test_orchestrator_cannot_gain_write_scope(root: Path, generate: Any, validate: Any) -> None:
    data = _profile(root, "orchestrator")
    data["write_scope"] = ["**/*"]
    _write_profile(root, "orchestrator", data)
    generate.generate(root)
    assert validate.run(root) == 1
    assert any("orchestrator debe tener write_scope vacío" in error for error in validate.ERRORS)


@pytest.mark.parametrize("name", ["programmer", "worker"])
@pytest.mark.parametrize("capability", ["publish", "merge"])
def test_implementers_must_forbid_publish_and_merge(
    root: Path, generate: Any, validate: Any, name: str, capability: str
) -> None:
    data = _profile(root, name)
    data["forbidden"] = [item for item in data["forbidden"] if item != capability]
    _write_profile(root, name, data)
    generate.generate(root)
    assert validate.run(root) == 1
    assert any(f"debe prohibir {capability}" in error for error in validate.ERRORS)


def test_missing_profile_fails(root: Path, generate: Any, validate: Any) -> None:
    (root / "agents" / "worker.yaml").unlink()
    generate.generate(root)
    assert validate.run(root) == 1
    assert any("perfiles incompletos" in error for error in validate.ERRORS)


def test_unknown_skill_and_self_handoff_fail(root: Path, generate: Any, validate: Any) -> None:
    data = _profile(root, "planner")
    data["allowed_skills"] = ["plan-specification", "role-back"]
    data["handoffs"] = ["planner"]
    _write_profile(root, "planner", data)
    generate.generate(root)
    assert validate.run(root) == 1
    assert any("role-*" in error for error in validate.ERRORS)
    assert any("delegarse a sí mismo" in error for error in validate.ERRORS)


def test_reviewer_without_implement_forbidden_fails(root: Path, generate: Any, validate: Any) -> None:
    data = _profile(root, "reviewer")
    data["forbidden"] = [item for item in data["forbidden"] if item != "implement"]
    _write_profile(root, "reviewer", data)
    generate.generate(root)
    assert validate.run(root) == 1
    assert any("reviewer nunca implementa" in error for error in validate.ERRORS)


def test_real_registry_in_repo_is_valid(validate: Any) -> None:
    assert validate.run(REPO_ROOT) == 0
