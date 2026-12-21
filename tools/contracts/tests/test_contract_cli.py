"""Contract loader, validators and rule renderer: errors are listed, never raised raw."""

from __future__ import annotations

import copy
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from contracts import env, loader, render_execution_contract, result, validate_contracts  # noqa: E402
from contracts.plan import parse_plan, render_plan  # noqa: E402

VALID: dict[str, Any] = {
    "schema_version": 1,
    "skill": "role-back",
    "execution_kind": "agent",
    "distribution": "standalone",
    "operations": [{"id": "x", "effect": "read", "dry_run": "yes", "idempotency": "yes"}],
}


def _errors(**changes: Any) -> str:
    data = copy.deepcopy(VALID)
    data.update(changes)
    return "; ".join(loader.validate_contract(data, skill_dir="role-back", catalog_skills={"role-back"}))


def test_valid_contract_has_no_errors() -> None:
    assert _errors() == ""
    assert _errors(dialect=loader.LEGACY_DIALECTS[0], handoffs=[{"skill": "role-back", "when": "x"}]) == ""


@pytest.mark.parametrize(
    ("changes", "expected"),
    [
        ({"schema_version": 2}, "unsupported schema_version: 2"),
        ({"dialect": "other"}, "unsupported dialect: other"),
        ({"skill": "Bad Name"}, "skill id invalid"),
        ({"skill": "role-front"}, "!= directory 'role-back'"),
        ({"execution_kind": "magic"}, "execution_kind invalid"),
        ({"distribution": "magic"}, "distribution invalid"),
        ({"operations": []}, "operations must be a non-empty list"),
        ({"operations": ["x"]}, "operation must be mapping"),
        ({"operations": VALID["operations"] * 2}, "duplicate operation id: x"),
        ({"operations": [{"id": "x", "effect": "boom"}]}, "operation x: bad effect"),
        ({"operations": [{"id": ["x"]}]}, "operation id must be a string"),
        ({"operations": [{"id": "x", "effect": ["read"]}]}, "bad effect"),
        ({"handoffs": ["x"]}, "handoff missing skill"),
        ({"handoffs": [{"skill": "Bad Name"}]}, "handoff skill invalid"),
        ({"handoffs": [{"skill": "role-none"}]}, "handoff skill does not exist: role-none"),
    ],
)
def test_each_problem_is_listed(changes: dict[str, Any], expected: str) -> None:
    assert expected in _errors(**changes)


def test_missing_keys_are_listed() -> None:
    errors = loader.validate_contract({}, skill_dir="role-back")
    assert {f"missing critical key: {key}" for key in loader.CRITICAL_KEYS} <= set(errors)


@pytest.mark.parametrize(
    ("front", "version"),
    [
        ('---\nmetadata:\n  version: "1.0.0"\n---\n', "1.0.0"),
        ("---\nmetadata: x\n---\n", None),
        ("---\n- x\n---\n", None),
        ("---\na: [\n---\n", None),
        ("---\nmetadata:\n", None),
        ("# no front\n", None),
    ],
)
def test_contract_version_follows_the_skill(tmp_path: Path, front: str, version: str | None) -> None:
    assert loader._skill_md_version(tmp_path) is None
    (tmp_path / "SKILL.md").write_text(front, encoding="utf-8")
    assert loader._skill_md_version(tmp_path) == version
    data = {**VALID, "skill_version": "9.9.9"}
    errors = "; ".join(loader.validate_contract(data, skill_dir="role-back", skill_path=tmp_path))
    assert ("metadata.version" in errors) is (version is not None)


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("a: 1\na: 2\n", "duplicate YAML key: 'a'"),
        ("- 1\n", "root must be"),
        ("a: [\n", "invalid YAML"),
        ("? [a]\n: 1\n", "invalid YAML"),
        ("a: " + "x" * 200_000, "contract too large"),
    ],
)
def test_strict_yaml(tmp_path: Path, text: str, expected: str) -> None:
    path = tmp_path / "contract.yaml"
    path.write_text(text, encoding="utf-8")
    with pytest.raises(loader.ContractError, match=expected):
        loader.load_yaml(path)
    path.write_text("a: {b: 1}\n", encoding="utf-8")
    assert loader.load_yaml(path) == {"a": {"b": 1}}


def test_plan_block_with_broken_yaml_is_a_value_error() -> None:
    plan = (ROOT / "scripts/tests/fixtures/plans/minimal.md").read_text(encoding="utf-8")
    fence = next(line for line in plan.splitlines() if line.startswith("```yaml"))
    for body in ("a: [", "? [a]\n: 1"):
        with pytest.raises(ValueError, match="YAML"):
            parse_plan(f"{fence}\n{body}\n```\n")
    with pytest.raises(ValueError, match="mapping"):
        parse_plan(f"{fence}\n- 1\n```\n")


def test_rendered_plan_parses_back() -> None:
    text = (ROOT / "scripts/tests/fixtures/plans/minimal.md").read_text(encoding="utf-8")
    document = parse_plan(text)
    data = {
        "schema_version": 1,
        "plan_id": document.plan_id,
        "base_revision": document.base_revision,
        "tasks": list(document.tasks),
    }
    assert parse_plan(render_plan(data)) == document


def test_registry_validation_of_this_repository(capsys: pytest.CaptureFixture[str]) -> None:
    assert validate_contracts.main([]) == 0
    assert "CONTRACTS: OK (registry" in capsys.readouterr().out
    for name, code in (("project-status", 0), ("web-owasp", 1), ("none", 1)):
        assert validate_contracts.main(["--skill-root", str(ROOT / "skills" / name)]) == code
        assert name in capsys.readouterr().out


def test_registry_validation_lists_what_is_wrong(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    assert validate_contracts.main(["--root", str(tmp_path)]) == 1
    assert "skills directory missing" in capsys.readouterr().out
    (tmp_path / "skills/demo").mkdir(parents=True)
    (tmp_path / "skills/demo/execution.yaml").touch()
    assert validate_contracts.main(["--root", str(tmp_path)]) == 1
    out = capsys.readouterr().out
    assert "[demo] forbidden execution.yaml" in out
    assert "registry tool project-status: skill missing from catalog" in out

    def broken(**_kwargs: object) -> None:
        raise ValueError("registry unreadable")

    monkeypatch.setattr(validate_contracts, "load_tools", broken)
    assert validate_contracts.main(["--root", str(tmp_path)]) == 1
    out = capsys.readouterr().out
    assert "registry unreadable" in out
    assert "missing required registry tool: project-status" in out


def test_rules_are_rendered_and_checked(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    main = render_execution_contract.main
    root = ["--root", str(tmp_path)]
    assert main(root) == 1
    assert "FAIL execution-contract render" in capsys.readouterr().err
    source = tmp_path / render_execution_contract.SOURCE
    source.parent.mkdir(parents=True)
    shutil.copy(ROOT / render_execution_contract.SOURCE, source)
    assert main([*root, "--check"]) == 1
    assert "stale" in capsys.readouterr().err
    assert not (tmp_path / ".cursor").exists()
    assert main(root) == 0
    assert main([*root, "--check"]) == 0
    capsys.readouterr()
    for path in render_execution_contract.OUTPUTS:
        assert (tmp_path / path).read_bytes() == (ROOT / path).read_bytes()
    (tmp_path / ".grok/rules/machineroom.md").write_text("edited", encoding="utf-8")
    assert main([*root, "--check"]) == 1
    assert capsys.readouterr().out == ".grok/rules/machineroom.md\n"
    source.write_text("---\na: 1\n---\n", encoding="utf-8")
    assert main(root) == 1
    assert "client frontmatter" in capsys.readouterr().err
    source.write_text("sin salto", encoding="utf-8")
    assert main(root) == 0
    assert (tmp_path / ".claude/rules/machineroom.md").read_text(encoding="utf-8") == "sin salto\n"


@pytest.mark.parametrize(
    ("outcome", "code"),
    [("succeeded", 0), ("partial", 1), ("awaiting_agent", 3), ("cancelled", 4), ("invented", 2)],
)
def test_exit_codes(outcome: str, code: int) -> None:
    assert result.exit_code_for(outcome) == code


def test_invalid_results_are_refused() -> None:
    base: dict[str, Any] = {"skill": "s", "skill_version": "1", "mode": "m"}
    assert '"outcome": "failed"' in result.dumps_result(result.build_result(**base, outcome="failed"))
    with pytest.raises(ValueError, match="invalid outcome: invented"):
        result.build_result(**base, outcome="invented")
    errors = result.validate_result({"actions": {"a": 1}})
    assert "actions must be a list" in errors
    assert "missing run_id" in errors
    assert "action must be a mapping" in result.validate_result({"actions": ["x"]})


def test_environment_values(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setenv("MR_TEST_VALUE", "x")
    assert (env.require_env("MR_TEST_VALUE", "h"), env.env_or("MR_TEST_VALUE", "d")) == ("x", "x")
    monkeypatch.setenv("MR_TEST_VALUE", "")
    with pytest.raises(SystemExit) as error:
        env.require_env("MR_TEST_VALUE", "ayuda")
    assert error.value.code == 2
    assert capsys.readouterr().err == "Falta la variable MR_TEST_VALUE: ayuda; ver .env.example\n"
    monkeypatch.delenv("MR_TEST_VALUE")
    assert env.env_or("MR_TEST_VALUE", "d") == "d"
