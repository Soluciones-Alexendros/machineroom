"""workspace-router/run.py: every command, with valid, missing and damaged state."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROUTER = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROUTER))
sys.path.insert(0, str(ROUTER.parent))

import run  # noqa: E402
from execution.ops import run_verified  # noqa: E402
from execution.registry import register_handler  # noqa: E402
from status_bump import load_status, resolve_awaiting_agent, status_path  # noqa: E402

LEGACY = run.importlib.import_module("harness.naming").LEGACY_PROJECT_DIRNAME


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    """Scaffold with the whole catalog enabled."""
    assert run.main(["--repo", str(tmp_path), "--init"]) == 0
    project = tmp_path / ".machineroom/project.yaml"
    text = project.read_text(encoding="utf-8").replace("  enabled: []", "  enabled: null")
    project.write_text(text, encoding="utf-8")
    return tmp_path


def cli(repo: Path, *args: str) -> int:
    return int(run.main(["--repo", str(repo), *args]))


def snapshot(root: Path) -> dict[str, bytes]:
    return {str(path.relative_to(root)): path.read_bytes() for path in root.rglob("*") if path.is_file()}


def edit(repo: Path, before: str, after: str) -> None:
    path = repo / ".machineroom/project.yaml"
    text = path.read_text(encoding="utf-8")
    assert before in text
    path.write_text(text.replace(before, after), encoding="utf-8")


def evidence(root: Path) -> str:
    def write(params: dict[str, Any]) -> int:
        (root / "spec.md").write_text(str(params["content"]), encoding="utf-8")
        return 0

    register_handler("specify", write)
    result = run_verified(
        "specify",
        {"repo": str(root), "path": "spec.md", "content": "# Spec\n"},
        repo=root,
        phase="DEFINE",
        skill="plan-specification",
        target=str(root),
        plan_id="fixture",
        task_id="spec",
        artifacts=["spec.md"],
        verifier=lambda _result, _repo: [{"kind": "spec_deliverable", "ok": True}],
    )
    return str(result.run_id)


def test_queries_never_write(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    before = snapshot(repo)
    assert cli(repo, "--list") == 0
    names = capsys.readouterr().out.split()
    assert "plan-testing" in names
    assert cli(repo, "--list", "--json") == 0
    assert json.loads(capsys.readouterr().out) == {"allowed_skills": names}
    assert cli(repo, "--status", "--json") == 0
    assert json.loads(capsys.readouterr().out)["phase"] == "DEFINE"
    assert cli(repo, "--status") == 0
    capsys.readouterr()
    assert cli(repo, "--phase", "VALIDATE") == 0
    assert "phase=VALIDATE skill=plan-testing" in capsys.readouterr().out
    assert cli(repo, "--phase", "DEFINE", "--json") == 0
    routed = json.loads(capsys.readouterr().out)
    assert (routed["skill"], routed["execution"]) == ("plan-specification", "route_only")
    assert snapshot(repo) == before


def test_init_keeps_existing_files_and_can_precede_a_query(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    for query in (["--list"], ["--phase", "DEFINE"]):
        assert cli(tmp_path, *query) == 2
        assert "missing" in capsys.readouterr().err
    assert not (tmp_path / ".machineroom").exists()
    # The template enables no skill: routing says so instead of guessing.
    assert cli(tmp_path, "--phase", "DEFINE", "--init") == 2
    assert "no skills allowed" in capsys.readouterr().err
    assert cli(tmp_path, "--list", "--init") == 0
    project = tmp_path / ".machineroom/project.yaml"
    project.write_text("name: mine\n", encoding="utf-8")
    capsys.readouterr()
    assert cli(tmp_path, "--init", "--json") == 0
    assert json.loads(capsys.readouterr().out)["init"] is True
    assert project.read_text(encoding="utf-8") == "name: mine\n"


@pytest.mark.parametrize(
    ("before", "after", "expected"),
    [
        ("profile: P1", "profile: P9", "profile must be one of"),
        ("  define: plan-specification", "  define: plan-continue", "define=plan-continue → project-status"),
        ("  define: plan-specification", "  define: unknown", "define=unknown (retired)"),
        ("  disabled: []", "  disabled: [plan-specification]", "refusing silent fallback"),
        ("  disabled: []", "  disabled: [nope]", "not in catalog: ['nope']"),
        ("  enabled: null", "  enabled: [nope]", "not in catalog: ['nope']"),
        ("  enabled: null", "  enabled: all", "must be a list of strings"),
        ("  - DEFINE", "  - LATER", "unknown phase 'LATER'"),
    ],
)
def test_route_refuses_a_wrong_project(
    repo: Path, capsys: pytest.CaptureFixture[str], before: str, after: str, expected: str
) -> None:
    edit(repo, before, after)
    assert cli(repo, "--phase", "DEFINE") == 2
    captured = capsys.readouterr()
    assert expected in captured.err
    assert "skill=" not in captured.out


@pytest.mark.parametrize("text", ["a: [", "- list\n", "phases: 3\n", "skills: []\nphases: []\nprofile: 1\n"])
@pytest.mark.parametrize(
    "command", [["--list"], ["--phase", "DEFINE"], ["--phase", "DEFINE", "--complete", "--run-id", "x"]]
)
def test_damaged_project_is_an_error_and_not_a_traceback(
    repo: Path, capsys: pytest.CaptureFixture[str], text: str, command: list[str]
) -> None:
    (repo / ".machineroom/project.yaml").write_text(text, encoding="utf-8")
    assert cli(repo, *command) == 2
    assert capsys.readouterr().err.startswith("ERROR: ")


@pytest.mark.parametrize("handoffs", ["[plan-testing]", "plan-testing", "{define: [plan-testing]}"])
def test_handoffs_must_map_names_to_names(repo: Path, capsys: pytest.CaptureFixture[str], handoffs: str) -> None:
    (repo / ".machineroom/project.yaml").write_text(f"handoffs: {handoffs}\n", encoding="utf-8")
    assert cli(repo, "--phase", "DEFINE") == 2
    assert "handoffs" in capsys.readouterr().err


@pytest.mark.parametrize("text", ["a: [", "- list\n", "schema_version: 99\n"])
@pytest.mark.parametrize("command", [["--status"], ["--migrate-status"], ["--phase", "DEFINE", "--awaiting-agent"]])
def test_damaged_status_is_an_error_and_is_kept(
    repo: Path, capsys: pytest.CaptureFixture[str], text: str, command: list[str]
) -> None:
    status_path(repo).write_text(text, encoding="utf-8")
    assert cli(repo, *command) == 2
    assert capsys.readouterr().err.startswith("ERROR: ")
    assert status_path(repo).read_text(encoding="utf-8") == text
    # Routing does not depend on the status file.
    assert cli(repo, "--phase", "DEFINE", "--json") == 0
    assert json.loads(capsys.readouterr().out)["status"]["version"] is None


def test_legacy_state_is_moved_only_on_request(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    legacy = tmp_path / LEGACY
    legacy.mkdir()
    (legacy / "status.yaml").write_text("phase: SCHEMAS\n", encoding="utf-8")
    for command in (["--status"], ["--list"], ["--phase", "DEFINE"], ["--migrate-status"]):
        assert cli(tmp_path, *command) == 2
        assert "FAIL state state_dir" in capsys.readouterr().err
    assert cli(tmp_path, "--phase", "DEFINE", "--awaiting-agent") == 2
    assert cli(tmp_path, "--phase", "DEFINE", "--complete", "--run-id", "x") == 2
    capsys.readouterr()
    assert cli(tmp_path, "--migrate", "--dry-run") == 0
    assert capsys.readouterr().out == "dry-run\n"
    assert legacy.is_dir()
    assert cli(tmp_path, "--migrate", "--json") == 0
    assert json.loads(capsys.readouterr().out)["migrated"] is True
    assert load_status(tmp_path)["phase"] == "SCHEMAS"
    legacy.mkdir()
    assert cli(tmp_path, "--migrate") == 2
    assert "two state directories" in capsys.readouterr().err


def test_migrate_status_persists_the_current_schema(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    status_path(repo).write_text("schema_version: 1\nphase: SCHEMAS\n", encoding="utf-8")
    assert cli(repo, "--migrate-status") == 0
    assert "schema_version: 2" in status_path(repo).read_text(encoding="utf-8")
    capsys.readouterr()
    assert cli(repo, "--migrate-status", "--json") == 0
    assert json.loads(capsys.readouterr().out)["phase"] == "SCHEMAS"


@pytest.mark.parametrize(
    ("args", "expected"),
    [
        ([], "--phase required"),
        (["--phase", "DEFINE", "--bump"], "--bump is disabled"),
        (["--phase", "DEFINE", "--complete"], "requires --run-id"),
        (["--migrate", "--status"], "--migrate cannot be combined with --status"),
        (["--migrate-status", "--list", "--phase", "DEFINE"], "cannot be combined with --list, --phase"),
    ],
)
def test_usage_errors(repo: Path, capsys: pytest.CaptureFixture[str], args: list[str], expected: str) -> None:
    before = snapshot(repo)
    assert cli(repo, *args) == 2
    assert expected in capsys.readouterr().err
    assert snapshot(repo) == before


def test_repo_must_be_a_directory(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert cli(tmp_path / "missing", "--list") == 2
    assert "not a directory" in capsys.readouterr().err


def test_complete_needs_evidence_of_an_allowed_phase(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    complete = ["--phase", "DEFINE", "--complete", "--run-id"]
    assert cli(repo, *complete, "00000000-0000-4000-8000-000000000000") == 2
    run_id = evidence(repo)
    edit(repo, "  - DEFINE\n", "")
    assert cli(repo, *complete, run_id) == 2
    assert "phase DEFINE not enabled" in capsys.readouterr().err
    edit(repo, "phases:\n", "phases:\n  - DEFINE\n")
    edit(repo, "  disabled: []", "  disabled: [plan-specification]")
    assert cli(repo, *complete, run_id) == 2
    assert "not in project allowlist" in capsys.readouterr().err
    assert load_status(repo)["advance"] == 0


def test_awaiting_phase_is_closed_by_its_evidence(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    """Regression: the CLI could mark a phase as awaiting but never complete it."""
    assert cli(repo, "--phase", "DEFINE", "--awaiting-agent") == 0
    assert load_status(repo)["awaiting_agent"] is True
    capsys.readouterr()
    complete = ["--phase", "DEFINE", "--complete", "--run-id"]
    assert cli(repo, *complete, "00000000-0000-4000-8000-000000000000") == 2
    assert load_status(repo)["awaiting_agent"] is True
    run_id = evidence(repo)
    assert cli(repo, *complete, run_id) == 0, capsys.readouterr().err
    status = load_status(repo)
    assert (status["awaiting_agent"], status["advance"], status["last_skill"]) == (False, 1, "plan-specification")
    # Same evidence again: accepted, recorded once.
    assert cli(repo, *complete, run_id, "--json") == 0
    assert load_status(repo)["advance"] == 1


def test_awaiting_another_phase_blocks_completion(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    run_id = evidence(repo)
    assert cli(repo, "--phase", "SCHEMAS", "--awaiting-agent", "--json") == 0
    capsys.readouterr()
    assert cli(repo, "--phase", "DEFINE", "--complete", "--run-id", run_id) == 2
    assert "awaiting_phase mismatch" in capsys.readouterr().err
    assert load_status(repo)["awaiting_phase"] == "SCHEMAS"


def test_resolve_is_a_noop_without_a_pending_phase(repo: Path) -> None:
    before = status_path(repo).read_bytes()
    resolved = resolve_awaiting_agent(repo, run_id="x", phase="DEFINE", write=False)
    assert resolved["_resolve_noop"] is True
    assert status_path(repo).read_bytes() == before
    with pytest.raises(ValueError, match="unknown phase"):
        resolve_awaiting_agent(repo, run_id="x", phase="LATER")
    with pytest.raises(ValueError, match="run_id required"):
        resolve_awaiting_agent(repo, run_id="", phase="DEFINE")
