"""Security workflow and reusable checkout contracts (mutation-pilot, CodeQL)."""

from __future__ import annotations

import os
from configparser import ConfigParser
from pathlib import Path
from typing import Any

import yaml

ROOT = Path(__file__).resolve().parents[3]
SECURITY = ROOT / ".github" / "workflows" / "security.yml"
MUTMUT_CFG = ROOT / "tools" / "validate" / "mutmut-pilot.cfg"
REUSABLE_STACKS = (
    "reusable-rust.yml",
    "reusable-python.yml",
    "reusable-node.yml",
    "reusable-static.yml",
)


def _mutmut_34_list(raw: str) -> list[str]:
    """Reproduce mutmut 3.4.0 setup.cfg list parsing (newline only, not commas)."""
    if "\n" in raw:
        return [item for item in raw.split("\n") if item]
    return [raw]


def _load_workflow(path: Path) -> dict[str, Any]:
    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    assert isinstance(data, dict)
    return data


def test_mutmut_pilot_cfg_splits_two_existing_files() -> None:
    parser = ConfigParser()
    read = parser.read(MUTMUT_CFG)
    assert read == [str(MUTMUT_CFG)]
    raw = parser.get("mutmut", "paths_to_mutate")
    paths = _mutmut_34_list(raw)
    assert paths == [
        "tools/validate/ci_gate.py",
        "tools/skill-router/route.py",
    ]
    for rel in paths:
        assert "," not in rel
        assert (ROOT / rel).is_file(), rel


def test_mutmut_pilot_cfg_also_copy_and_tests_dir_are_lists() -> None:
    parser = ConfigParser()
    parser.read(MUTMUT_CFG)
    also_copy = _mutmut_34_list(parser.get("mutmut", "also_copy"))
    tests_dir = _mutmut_34_list(parser.get("mutmut", "tests_dir"))
    assert also_copy == ["tools/", "skills/", "skill-index.json"]
    assert tests_dir == [
        "tools/validate/tests/test_ci_gate.py",
        "tools/skill-router/tests/test_route.py",
    ]
    assert "tools/validate/tests" not in tests_dir
    assert (ROOT / "tools").is_dir()
    assert (ROOT / "skills").is_dir()
    # skill-index.json is generated and gitignored; mutmut skips missing also_copy paths.
    for rel in tests_dir:
        assert (ROOT / rel).is_file(), rel


def test_security_workflow_copies_committed_mutmut_cfg() -> None:
    text = SECURITY.read_text(encoding="utf-8")
    assert "tools/validate/mutmut-pilot.cfg" in text
    assert "paths_to_mutate=" not in text
    data = _load_workflow(SECURITY)
    job = data["jobs"]["mutation-pilot"]
    runs = [step.get("run", "") for step in job["steps"] if isinstance(step, dict)]
    assert any("cp tools/validate/mutmut-pilot.cfg setup.cfg" in run for run in runs)


def _mutmut_34_module_name(rel: str) -> str:
    """Reproduce mutmut 3.4.0 module names from source paths (only `src.` is stripped)."""
    path = Path(rel)
    name = str(path)[: -len(path.suffix)].replace(os.sep, ".")
    if name.startswith("src."):
        return name[4:]
    return name


def test_pilot_tests_load_modules_under_mutmut_path_names() -> None:
    mapping = {
        "tools/validate/ci_gate.py": ROOT / "tools" / "validate" / "tests" / "test_ci_gate.py",
        "tools/skill-router/route.py": ROOT / "tools" / "skill-router" / "tests" / "test_route.py",
    }
    for source, test_path in mapping.items():
        module = _mutmut_34_module_name(source)
        text = test_path.read_text(encoding="utf-8")
        assert f'MUTMUT_MODULE = "{module}"' in text, test_path
        assert "spec_from_file_location(MUTMUT_MODULE" in text, test_path
        assert "ci_gate_mod" not in text
        assert 'spec_from_file_location("skill_route"' not in text


def test_security_pr_trigger_covers_pilot_paths() -> None:
    # Read the YAML text: PyYAML 1.1 turns the key `on` into boolean True.
    text = SECURITY.read_text(encoding="utf-8")
    assert "\n  pull_request:\n" in text
    for path in (
        ".github/workflows/security.yml",
        "tools/validate/mutmut-pilot.cfg",
        "tools/validate/ci_gate.py",
        "tools/skill-router/route.py",
        "tools/validate/tests/test_ci_gate.py",
        "tools/skill-router/tests/test_route.py",
    ):
        assert f'- "{path}"' in text, path


def test_reusable_checkouts_omit_explicit_ref_and_repository() -> None:
    for name in REUSABLE_STACKS:
        path = ROOT / ".github" / "workflows" / name
        data = _load_workflow(path)
        checkouts = 0
        for job in data["jobs"].values():
            if not isinstance(job, dict):
                continue
            for step in job.get("steps") or []:
                if not isinstance(step, dict):
                    continue
                uses = str(step.get("uses", ""))
                if not uses.startswith("actions/checkout@"):
                    continue
                checkouts += 1
                with_ = step.get("with") or {}
                assert "ref" not in with_, f"{name} checkout sets ref={with_.get('ref')!r}"
                assert "repository" not in with_, f"{name} checkout sets repository"
                assert with_.get("persist-credentials") is False
        assert checkouts > 0, name
