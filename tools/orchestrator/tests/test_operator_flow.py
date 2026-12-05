"""Plan, run and recover evidence through the public entry point."""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def _run_cli(env: dict[str, str]) -> list[str]:
    if rust := env.get("MR_TEST_RUST_BIN"):
        env["MR_SOURCE"] = str(ROOT)
        return [rust, "run"]
    return [sys.executable, str(ROOT / "tools/operator_cli.py"), "run"]


def _init_consumer(tmp_path: Path) -> Path:
    repo = tmp_path / "consumer"
    repo.mkdir()
    subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
    (repo / "README.md").write_text("# Consumer\n")
    subprocess.run(["git", "add", "README.md"], cwd=repo, check=True)
    subprocess.run(
        ["git", "-c", "user.name=test", "-c", "user.email=test@local", "commit", "--no-gpg-sign", "-qm", "base"],
        cwd=repo,
        check=True,
    )
    return repo


def test_operator_runs_the_reviewed_change_in_an_isolated_repo(tmp_path: Path) -> None:
    repo = _init_consumer(tmp_path)
    fixture = tmp_path / "grok"
    fixture.write_text(
        "#!/usr/bin/env python3\n"
        "from pathlib import Path\n"
        "Path('propuesta-de-cambio.md').write_text('# Inicio de sesión\\n## Alcance\\nValidar el formulario.\\n## Casos de prueba\\nRechazar una clave vacía.\\n')\n"
        """print('{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"ok"}],"stopReason":"stop"}}')\n"""
    )
    fixture.chmod(0o755)
    env = {**os.environ, "PATH": f"{tmp_path}:{os.environ['PATH']}"}
    cli = [sys.executable, str(ROOT / "tools/operator_cli.py")]
    plan = tmp_path / "plan.json"
    subprocess.run([*cli, "plan", "prepara un cambio con pruebas", "--out", str(plan)], env=env, cwd=repo, check=True)
    run_cli = _run_cli(env)
    run = subprocess.run([*run_cli, str(plan)], env=env, cwd=repo, capture_output=True, text=True, check=False)
    assert run.returncode == 0, (run.stdout, run.stderr)
    assert not (repo / "propuesta-de-cambio.md").exists()
    [manifest] = (repo / ".machineroom/runs").glob("*/integrated.manifest.json")
    assert json.loads(manifest.read_text())["files"] == ["propuesta-de-cambio.md"]
    assert list((repo / ".machineroom/evidence").glob("*.json"))
    reviewed = plan.read_bytes()
    tampered = json.loads(plan.read_text())
    tampered["tasks"]["tasks"][0]["write_scope"] = ["foreign.txt"]
    plan.write_text(json.dumps(tampered))
    before = manifest.read_bytes()
    rejected = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert rejected.returncode == 2
    assert "el plan guardado o la revisión Git ha cambiado" in rejected.stderr
    assert list((repo / ".machineroom/runs").glob("*/integrated.manifest.json")) == [manifest]
    assert manifest.read_bytes() == before
    plan.write_bytes(reviewed)
    evidence_dir = repo / ".machineroom/evidence"
    [receipt] = evidence_dir.glob("*.json")
    evidence = json.loads(receipt.read_text())
    [patch] = [repo / artifact["path"] for artifact in evidence["artifacts"] if artifact["path"].endswith(".patch")]
    decoy = repo / ".machineroom/runs/zz-unrelated" / patch.name
    decoy.parent.mkdir()
    decoy.write_bytes(b"unrelated patch")
    resumed = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert resumed.returncode == 0, (resumed.stdout, resumed.stderr)
    assert list(evidence_dir.glob("*.json")) == [receipt]
    original_patch = patch.read_bytes()
    patch.write_bytes(b"changed after verification")
    corrupt = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert corrupt.returncode == 2, (corrupt.stdout, corrupt.stderr)
    assert "artifact content mismatch" in corrupt.stderr
    assert list(evidence_dir.glob("*.json")) == [receipt]
    patch.write_bytes(original_patch)
    subprocess.run(
        [
            "git",
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@local",
            "commit",
            "--no-gpg-sign",
            "-qm",
            "changed",
            "--allow-empty",
        ],
        cwd=repo,
        check=True,
    )
    stale = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert stale.returncode == 2
    assert "el plan guardado o la revisión Git ha cambiado" in stale.stderr
    assert manifest.read_bytes() == before


def test_run_blocks_unsupported_orchestration_without_creating_state(tmp_path: Path) -> None:
    repo = _init_consumer(tmp_path)
    cli = [sys.executable, str(ROOT / "tools/operator_cli.py")]
    plan = tmp_path / "plan.json"
    subprocess.run(
        [*cli, "plan", "prepara un cambio con pruebas", "--harness", "codex", "--out", str(plan)],
        cwd=repo,
        check=True,
        capture_output=True,
        timeout=15,
    )
    reviewed = plan.read_bytes()
    env = dict(os.environ)
    run_cli = _run_cli(env)
    for _ in range(2):
        run = subprocess.run(
            [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
        )
        assert run.returncode == 3
        assert run.stdout == ""
        assert "adaptador de orquestación no disponible para codex" in run.stderr
        assert plan.read_bytes() == reviewed
        assert not (repo / ".machineroom").exists()
