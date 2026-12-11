"""Contract cases for the public canonical validation entry point."""

import importlib.util
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
VALIDATE = ROOT / "run-validation.sh"


@pytest.mark.parametrize(
    ("flags", "diagnostic"),
    [
        (["--unknown"], "invalid flag: --unknown"),
        (["--pytest-only", "--skip-pytest"], "are mutually exclusive"),
    ],
)
def test_validate_rejects_bad_usage(tmp_path: Path, flags: list[str], diagnostic: str) -> None:
    result = subprocess.run(
        ["bash", str(VALIDATE), *flags], cwd=tmp_path, check=False, capture_output=True, text=True, timeout=10
    )
    assert result.returncode == 2
    assert result.stdout == ""
    assert diagnostic in result.stderr
    assert list(tmp_path.iterdir()) == []


@pytest.mark.parametrize("index_exists", [False, True])
def test_check_index_reports_drift_without_writing(tmp_path: Path, index_exists: bool) -> None:
    spec = importlib.util.spec_from_file_location(
        "skill_index_generate", ROOT / "tools" / "skill-index" / "generate.py"
    )
    assert spec is not None and spec.loader is not None
    generate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(generate)
    if generate.resolve_binary(ROOT) is None:
        pytest.skip("not_run: no mr binary (compila runtime/ o define MR_BIN)")
    (tmp_path / "package.json").write_text('{"version": "1.0.0"}', encoding="utf-8")
    skill = tmp_path / "skills" / "demo"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text(
        "---\nname: demo\ndescription: Fixture skill\nmetadata:\n  domain: role\n---\n# Demo\n",
        encoding="utf-8",
    )
    scripts = tmp_path / "scripts"
    scripts.mkdir()
    shutil.copy2(ROOT / "scripts" / "preflight.sh", scripts / "preflight.sh")
    tools = tmp_path / "tools"
    tools.mkdir()
    (tools / "skill-index").symlink_to(ROOT / "tools/skill-index", target_is_directory=True)
    docs = tmp_path / "docs"
    docs.mkdir()
    table = (
        "<!-- SKILL-INDEX:START -->\n| Skill | Domain | Description |\n| --- | --- | --- |\n<!-- SKILL-INDEX:END -->\n"
    )
    (tmp_path / "README.md").write_text(table, encoding="utf-8")
    (docs / "TAXONOMY.md").write_text(table, encoding="utf-8")
    index = tmp_path / "skill-index.json"
    if index_exists:
        index.write_text("{}\n", encoding="utf-8")
    result = subprocess.run(
        ["bash", str(VALIDATE), "--smoke-only", "--check-index"],
        cwd=tmp_path,
        env={**os.environ, "PATH": f"{Path(sys.executable).parent}:{os.environ['PATH']}"},
        check=False,
        capture_output=True,
        text=True,
        timeout=10,
    )
    assert result.returncode == 1
    assert "[6] Router smoke" not in result.stdout
    if index_exists:
        assert "skill-index.json distinto del generador" in result.stderr
        assert index.read_bytes() == b"{}\n"
    else:
        assert "falta skill-index.json" in result.stderr
        assert not index.exists()
