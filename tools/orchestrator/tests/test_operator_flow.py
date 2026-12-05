"""Plan, run and recover evidence through the public entry point."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.bootstrap import LOCK_NAME, _lock_bytes  # noqa: E402


def _run_cli(env: dict[str, str]) -> list[str]:
    if rust := env.get("MR_TEST_RUST_BIN"):
        env["MR_SOURCE"] = str(ROOT)
        return [rust, "run"]
    return [sys.executable, str(ROOT / "tools/operator_cli.py"), "run"]


def _installed_run_cli(tmp_path: Path, repo: Path, env: dict[str, str]) -> list[str]:
    if not (rust := env.get("MR_TEST_RUST_BIN")):
        return _run_cli(env)

    binary = Path(rust).resolve(strict=True)
    source = tmp_path / "release"
    tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT, timeout=15)
    # Copy the tracked working files so the test also verifies local source changes.
    for raw_path in tracked.split(b"\0")[:-1]:
        relative = Path(os.fsdecode(raw_path))
        destination = source / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / relative, destination, follow_symlinks=False)
    (source / "bin").mkdir(exist_ok=True)
    shutil.copy2(binary, source / "bin/mr")
    shutil.copy2(binary.with_name("mr-mcp"), source / "bin/mr-mcp")
    (source / LOCK_NAME).write_bytes(_lock_bytes(source))

    home = tmp_path / "home"
    home.mkdir()
    executables = tmp_path / "path"
    executables.mkdir()
    git = shutil.which("git", path=env["PATH"])
    assert git is not None
    (executables / "git").symlink_to(git)
    (executables / "grok").symlink_to(tmp_path / "grok")
    env.clear()
    env.update(
        PATH=str(executables),
        HOME=str(home),
        XDG_DATA_HOME=str(tmp_path / "data"),
        XDG_CACHE_HOME=str(tmp_path / "cache"),
    )
    assert all(shutil.which(executable, path=env["PATH"]) is None for executable in ("python", "python3", "uv"))
    install = subprocess.run(
        [binary, "install", "--source", source],
        env=env,
        cwd=repo,
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert install.returncode == 0, (install.stdout, install.stderr)
    assert json.loads(install.stdout)["operator_bundle"]
    source.rename(tmp_path / "verified-source")
    installed = home / ".machineroom/bin/mr"
    assert installed.resolve(strict=True).is_relative_to(tmp_path / "data")
    # The kernel canary separately exercises sandboxed init on a fresh project.
    state = repo / ".machineroom"
    state.mkdir()
    for template in ("project.yaml", "status.yaml"):
        shutil.copy2(ROOT / "templates" / "harness" / template, state)
    return [str(installed), "run"]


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
        "#!/bin/sh\n"
        "printf '%s\\n' '# Inicio de sesión' '## Alcance' 'Validar el formulario.' "
        "'## Casos de prueba' 'Rechazar una clave vacía.' > propuesta-de-cambio.md\n"
        "printf '%s\\n' '{\"type\":\"end\",\"stopReason\":\"end_turn\"}'\n"
    )
    fixture.chmod(0o755)
    env = {**os.environ, "PATH": f"{tmp_path}:{os.environ['PATH']}"}
    cli = [sys.executable, str(ROOT / "tools/operator_cli.py")]
    plan = tmp_path / "plan.json"
    intention = "prepara un cambio con pruebas"
    expected = subprocess.run(
        [*cli, "plan", intention], env=env, cwd=repo, check=True, capture_output=True, text=True, timeout=15
    )
    run_cli = _installed_run_cli(tmp_path, repo, env)
    subprocess.run(
        [*run_cli[:-1], "plan", intention, "--out", str(plan)], env=env, cwd=repo, check=True, timeout=15
    )
    assert json.loads(plan.read_text()) == json.loads(expected.stdout)
    if "MR_TEST_RUST_BIN" in os.environ:
        original_plan = plan.read_bytes()
        duplicate = subprocess.run(
            [*run_cli[:-1], "plan", intention, "--out", str(plan)],
            env=env,
            cwd=repo,
            check=False,
            capture_output=True,
            timeout=15,
        )
        assert duplicate.returncode == 2
        assert plan.read_bytes() == original_plan
    run = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, capture_output=True, text=True, timeout=90, check=False
    )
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
    fixture.write_text("#!/bin/sh\nexit 42\n")
    resumed = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert resumed.returncode == 0, (resumed.stdout, resumed.stderr)
    assert list(evidence_dir.glob("*.json")) == [receipt]
    if "MR_TEST_RUST_BIN" in os.environ:
        manifest.write_bytes(b"changed after integration")
        corrupt_manifest = subprocess.run(
            [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
        )
        assert corrupt_manifest.returncode == 2, (corrupt_manifest.stdout, corrupt_manifest.stderr)
        assert "artifact content mismatch" in corrupt_manifest.stderr
        manifest.write_bytes(before)
    original_patch = patch.read_bytes()
    patch.write_bytes(b"changed after verification")
    corrupt = subprocess.run(
        [*run_cli, str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
    )
    assert corrupt.returncode == 2, (corrupt.stdout, corrupt.stderr)
    assert "artifact content mismatch" in corrupt.stderr
    assert list(evidence_dir.glob("*.json")) == [receipt]
    patch.write_bytes(original_patch)
    if os.environ.get("MR_TEST_RUST_BIN"):
        overlap = subprocess.run(
            [*cli, "run", str(plan)], env=env, cwd=repo, check=False, capture_output=True, text=True, timeout=15
        )
        assert overlap.returncode == 0, (overlap.stdout, overlap.stderr)
        assert list(evidence_dir.glob("*.json")) == [receipt]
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
    env = {**os.environ, "XDG_CACHE_HOME": str(tmp_path / "cache")}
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
