"""Canary flow with fake `mr` and `opencode` executables: real subprocesses, no network."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import arch_canary, benchmark_hooks, policy  # noqa: E402
from harness.installer import Harness  # noqa: E402
from harness.subprocess_run import kill_process_group  # noqa: E402

PASS_B = json.dumps({"capabilities": {"A": "pass", "B": "pass"}, "checks": [{"level": "B", "outcome": "pass"}]})


def _script(path: Path, body: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    path.chmod(0o700)
    return path


@pytest.fixture
def env(tmp_path: Path) -> dict[str, str]:
    (tmp_path / "home").mkdir()
    return {"PATH": f"{tmp_path / 'path'}:{os.environ['PATH']}", "HOME": str(tmp_path / "home")}


def test_mr_prefers_the_payload_then_path_then_reports_it_missing(tmp_path: Path, env: dict[str, str]) -> None:
    source = tmp_path / "source"
    missing = arch_canary._mr(source, "status", env={**env, "PATH": str(tmp_path / "path")})
    assert (missing.returncode, missing.stdout) == (127, "")
    assert "mr binary not found" in missing.stderr
    _script(tmp_path / "path/mr", 'echo "path $*"')
    assert arch_canary._mr(source, "status", env=env).stdout == "path status\n"
    _script(source / "bin/mr", 'echo "payload $*"')
    assert arch_canary._mr(source, "status", env=env).stdout == "payload status\n"


@pytest.mark.parametrize(
    ("stdout", "code", "expected"),
    [
        ("not json", 1, {"outcome": "fail", "exit_code": 1, "detail": "boom"}),
        ('{"capabilities":{"A":"great"}}', 0, {"outcome": "fail", "exit_code": 0, "detail": "boom"}),
        ('{"capabilities":{"A":"pass"}}', 1, {"outcome": "fail", "exit_code": 1}),
        ('{"capabilities":{"A":"blocked"}}', 3, {"outcome": "blocked", "exit_code": 3}),
    ],
)
def test_doctor_result_never_upgrades_a_failure(stdout: str, code: int, expected: dict[str, Any]) -> None:
    result = arch_canary._doctor_result(subprocess.CompletedProcess([], code, stdout, "boom"), "A")
    result.pop("report", None)
    assert result == expected


@pytest.mark.parametrize(
    ("body", "detail"),
    [("echo ready", "did not report a version"), (None, "failed (errno 8")],
)
def test_client_that_cannot_report_a_version_fails(tmp_path: Path, body: str | None, detail: str) -> None:
    binary = _script(tmp_path / "opencode", body or "")
    if body is None:
        binary.write_bytes(b"\x7fELF broken")
    report = arch_canary._probe_client("opencode", None, {"PATH": str(tmp_path)})
    assert report["outcome"] == "fail"
    assert detail in report["detail"]


def _opencode(tmp_path: Path, body: str) -> None:
    _script(tmp_path / "path/opencode", f"exec {sys.executable} -c '{body}' \"$@\"")


SERVER = """
import socket, sys
s = socket.create_server(("127.0.0.1", int(sys.argv[sys.argv.index("--port") + 1])))
while True: s.accept()[0].close()
"""


def test_opencode_discovery_retries_and_stops_its_server(
    tmp_path: Path, env: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    project, source = tmp_path / "project", tmp_path / "source"
    project.mkdir()
    _opencode(tmp_path, SERVER.replace("'", '"'))
    # First answer: the server is still indexing. Second: discovery passes.
    _script(
        source / "bin/mr",
        f'echo "$MR_OPENCODE_NATIVE_OPT_IN $MR_OPENCODE_NATIVE_SERVER ${{#OPENCODE_PASSWORD}}" >> "$HOME/calls"\n'
        f'[ "$(wc -l < "$HOME/calls")" -gt 1 ] && echo \'{PASS_B}\'',
    )
    monkeypatch.setattr(time, "sleep", lambda _seconds: None)
    servers: list[subprocess.Popen[str]] = []
    kill = kill_process_group

    def record(process: subprocess.Popen[str]) -> None:
        servers.append(process)
        kill(process)

    monkeypatch.setattr(arch_canary, "kill_process_group", record)
    report = arch_canary._native_discovery(Harness.OPENCODE, project, source, env)
    assert report == {"outcome": "pass", "checks": [{"level": "B", "outcome": "pass"}]}
    calls = (tmp_path / "home/calls").read_text(encoding="utf-8").splitlines()
    assert len(calls) == 2
    opt_in, server, password_length = calls[0].split()
    assert (opt_in, password_length) == ("1", "48")
    assert server.startswith("http://127.0.0.1:")
    assert servers[0].returncode is not None


def test_opencode_server_that_exits_is_blocked(tmp_path: Path, env: dict[str, str]) -> None:
    project = tmp_path / "project"
    project.mkdir()
    _opencode(tmp_path, "raise SystemExit(3)")
    report = arch_canary._native_discovery(Harness.OPENCODE, project, tmp_path, env)
    assert report == {"outcome": "blocked", "detail": "isolated OpenCode server failed to start"}


def test_native_discovery_reports_a_missing_client(tmp_path: Path, env: dict[str, str]) -> None:
    project = tmp_path / "project"
    project.mkdir()
    report = arch_canary._native_discovery(Harness.OPENCODE, project, tmp_path, {**env, "PATH": "/nonexistent"})
    assert report == {"outcome": "fail", "detail": "native discovery failed (FileNotFoundError)"}
    _script(tmp_path / "source/bin/mr", f"echo '{PASS_B}'")
    codex = arch_canary._native_discovery(Harness.CODEX, project, tmp_path / "source", env)
    assert codex["outcome"] == "pass"


def test_hook_benchmark_runs_the_real_script(tmp_path: Path, env: dict[str, str]) -> None:
    missing = arch_canary._hook_benchmark(env)
    assert missing["outcome"] == "fail"
    assert "No such file" in missing["detail"]
    runtime = tmp_path / "home/.machineroom"
    binary = _script(
        runtime / "bin/mr",
        'if [ "$2" = shell-gate ]; then echo \'{"permission":"allow"}\'; else echo \'{"additional_context":"x"}\'; fi',
    )
    (runtime / ".runtime-manifest.json").write_text('{"version":"1","digest":"d"}', encoding="utf-8")
    (runtime / ".cursor").mkdir()
    hooks = {
        event: [{"command": f"{binary} hook {hook} --protocol cursor"}]
        for event, hook in (("beforeShellExecution", "shell-gate"), ("sessionStart", "session-start"))
    }
    (runtime / ".cursor/hooks.json").write_text(json.dumps({"hooks": hooks}), encoding="utf-8")
    report = arch_canary._hook_benchmark(env)
    assert report["outcome"] == "measured", report
    assert report["metrics"]["samples"] == 100


@pytest.mark.parametrize("stdout", ["[]", "{}", "broken"])
def test_hook_benchmark_without_metrics_fails(
    monkeypatch: pytest.MonkeyPatch, env: dict[str, str], stdout: str
) -> None:
    done = subprocess.CompletedProcess([], 0, stdout, "")
    monkeypatch.setattr(arch_canary, "_call", lambda *_args, **_kwargs: done)
    assert arch_canary._hook_benchmark(env)["outcome"] == "fail"


@pytest.mark.parametrize(
    ("failing", "expected"),
    [
        ("install --version", {"level_a": "not_run", "level_b": "not_run"}),
        ("install --harness", {"level_a": "fail", "level_b": "not_run"}),
        ("doctor", {"level_a": "fail", "level_b": "not_run"}),
        ("--user", {"level_a": "pass", "level_b": "fail"}),
    ],
)
def test_canary_stops_each_client_at_its_first_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, failing: str, expected: dict[str, str]
) -> None:
    source = tmp_path / "source"
    _script(
        source / "bin/mr",
        f'case "$*" in *"{failing}"*) echo boom >&2; exit 1;; esac\necho \'{PASS_B}\'',
    )
    (source / "package.json").write_text('{"version":"1.0.0"}', encoding="utf-8")
    monkeypatch.setattr(arch_canary, "_probe_client", lambda *_: {"outcome": "pass"})
    report = arch_canary.run_canary(source, "local", {}, benchmark_hooks=failing == "install --version")
    grok = report["harnesses"]["grok-build"]
    assert {level: grok[level]["outcome"] for level in expected} == expected
    assert report["outcome"] == "fail"
    if failing == "install --version":
        assert report["runtime_error"] == "boom"
        assert report["hook_benchmark"]["outcome"] == "not_run"


def test_canary_command_line(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    pins = tmp_path / "pins.json"
    seen: dict[str, Any] = {}

    def fake(source: Path, image: str, pinned: dict[str, str], *, benchmark_hooks: bool) -> dict[str, str]:
        seen.update(source=source, image=image, pins=pinned, benchmark=benchmark_hooks)
        return {"outcome": "pass" if pinned else "fail"}

    monkeypatch.setattr(arch_canary, "run_canary", fake)
    argv = ["arch_canary.py", "--source", str(tmp_path), "--image", "x"]
    monkeypatch.setattr(sys, "argv", argv)
    assert arch_canary.main() == 1
    pins.write_text(json.dumps({harness.value: "1.0.0" for harness in Harness}), encoding="utf-8")
    monkeypatch.setattr(sys, "argv", [*argv, "--pins", str(pins), "--benchmark-hooks"])
    assert arch_canary.main() == 0
    assert seen["benchmark"] is True and seen["source"] == tmp_path
    capsys.readouterr()
    pins.write_text('{"codex": "1.0.0"}', encoding="utf-8")
    with pytest.raises(SystemExit):
        arch_canary.main()
    assert "must name each supported harness" in capsys.readouterr().err


@pytest.mark.parametrize(
    ("body", "expected"),
    [("echo x >&2", "x"), ("date +%N", "output varies between samples")],
)
def test_benchmark_rejects_unstable_hooks(tmp_path: Path, body: str, expected: str) -> None:
    hook = _script(tmp_path / "hook", body)
    with pytest.raises(ValueError, match=expected):
        benchmark_hooks.measure([str(hook)], "", 1)


@pytest.mark.parametrize(
    ("hooks", "expected"),
    [
        ({}, "missing installed hook configuration"),
        ({"hooks": {"stop": {}}}, "invalid installed hook configuration"),
        ({"hooks": {"stop": [1, {"command": "x"}]}}, "no installed end hook"),
        ({"hooks": {"stop": [{"command": "/no/mr hook end --protocol cursor"}]}}, "does not point to"),
    ],
)
def test_benchmark_needs_the_installed_hook(tmp_path: Path, hooks: dict[str, Any], expected: str) -> None:
    (tmp_path / ".cursor").mkdir()
    (tmp_path / ".cursor/hooks.json").write_text(json.dumps(hooks), encoding="utf-8")
    with pytest.raises(ValueError, match=expected):
        benchmark_hooks._configured_hook(tmp_path, "stop", "end")


def test_benchmark_command_line(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(benchmark_hooks, "benchmark", lambda runtime, samples: {"r": str(runtime), "n": samples})
    argv = ["benchmark_hooks.py", "--runtime", str(tmp_path), "--samples"]
    monkeypatch.setattr(sys, "argv", [*argv, "3"])
    assert benchmark_hooks.main() == 0
    assert json.loads(capsys.readouterr().out) == {"r": str(tmp_path), "n": 3}
    monkeypatch.setattr(sys, "argv", [*argv, "0"])
    with pytest.raises(SystemExit):
        benchmark_hooks.main()


def test_kill_process_group_reaches_the_children(tmp_path: Path) -> None:
    pid_file = tmp_path / "child"
    with subprocess.Popen(
        ["sh", "-c", f"sleep 60 & echo $! > {pid_file}; echo ready; wait"],
        stdout=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as process:
        assert process.stdout is not None
        assert process.stdout.readline() == "ready\n"
        kill_process_group(process)
        # EOF arrives only when the child that inherited the pipe is gone too.
        assert process.stdout.read() == ""
        process.wait(timeout=5)
        kill_process_group(process)
    assert process.returncode == -9


def test_policy_refuses_shell_and_keeps_env_consistent() -> None:
    with pytest.raises(ValueError, match="arbitrary shell is disabled"):
        policy.build_policy(harness="codex", task={}, allow_shell=True)
    built = policy.build_policy(harness="codex", task={}, parent_env={"PATH": "/bin", "AWS_REGION": "x"})
    assert built.env_mapping() == {"PATH": "/bin"}
    assert built.tools == policy.READ_TOOLS
    assert built.as_artifact()["env_names"] == ["PATH"]
    for name in ("AWS_REGION", "my_token_file", "SSH_AUTH_SOCK", "auth"):
        assert policy.is_sensitive_env(name), name
    assert not policy.is_sensitive_env("LANG")
