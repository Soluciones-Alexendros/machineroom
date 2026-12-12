"""Check client availability and installed Machineroom levels A and B in isolation."""

from __future__ import annotations

import argparse
import json
import os
import re
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from harness.installer import HARNESS_SPECS, Harness
from harness.subprocess_run import kill_process_group

NATIVE_OPT_IN = "MR_OPENCODE_NATIVE_OPT_IN"
NATIVE_SERVER = "MR_OPENCODE_NATIVE_SERVER"

ROOT = Path(__file__).resolve().parents[2]
VERSION = re.compile(r"\bv?(\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?)\b")


def _call(script: str, *args: str, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(ROOT / "tools/harness" / script), *args],
        capture_output=True,
        text=True,
        check=False,
        env=env,
        cwd=env["HOME"],
        timeout=120,
    )


def _mr(source: Path, *args: str, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    binary = source / "bin/mr"
    command = str(binary) if binary.is_file() else shutil.which("mr", path=env["PATH"])
    if command is None:
        return subprocess.CompletedProcess(
            ["mr", *args],
            127,
            "",
            "mr binary not found: expected bin/mr in the source payload or mr on PATH",
        )
    return subprocess.run(
        [command, *args],
        capture_output=True,
        text=True,
        check=False,
        env=env,
        cwd=env["HOME"],
        timeout=120,
    )


def _probe_client(binary: str, expected: str | None, env: dict[str, str]) -> dict[str, str]:
    executable = shutil.which(binary, path=env["PATH"])
    if executable is None:
        return {"outcome": "not_run", "detail": f"{binary} missing from PATH"}
    try:
        result = subprocess.run(
            [executable, "--version"], env=env, text=True, capture_output=True, check=False, timeout=30
        )
    except OSError as exc:
        return {"outcome": "fail", "detail": f"{binary} --version failed (errno {exc.errno}: {exc.strerror})"}
    except subprocess.SubprocessError as exc:
        return {"outcome": "fail", "detail": f"{binary} --version failed ({type(exc).__name__})"}
    if result.returncode:
        return {"outcome": "fail", "detail": f"{binary} --version exited {result.returncode}"}
    version = VERSION.search(result.stdout.strip() or result.stderr.strip())
    if version is None:
        return {"outcome": "fail", "detail": f"{binary} --version did not report a version"}
    observed = version.group(1)
    if expected is not None and observed != expected:
        return {"outcome": "fail", "version": observed, "detail": f"expected {expected}"}
    return {"outcome": "pass", "version": observed}


def _doctor_result(result: subprocess.CompletedProcess[str], level: str) -> dict[str, Any]:
    try:
        report = json.loads(result.stdout)
        outcome = report["capabilities"][level]
        if outcome not in {"pass", "fail", "blocked", "not_run"}:
            raise ValueError(f"unknown level {level} outcome")
        if level == "B":
            # Grok's user-only probe deliberately uses a project without skill links.
            checks = [check for check in report["checks"] if check["level"] == level]
            if not checks:
                raise ValueError("no level B check was reported")
            return {"outcome": outcome, "checks": checks}
    except (ValueError, KeyError, TypeError):
        return {
            "outcome": "fail",
            "exit_code": result.returncode,
            "detail": result.stderr.strip() or f"doctor did not report level {level}",
        }
    if level == "A" and outcome == "pass" and result.returncode:
        outcome = "fail"
    return {"outcome": outcome, "exit_code": result.returncode, "report": report}


def _check_native(harness: Harness, project: Path, source: Path, env: dict[str, str]) -> dict[str, Any]:
    result = _mr(
        source,
        "doctor",
        "--harness",
        harness.value,
        "--target",
        str(project),
        "--source",
        str(source),
        "--native",
        "--json",
        env=env,
    )
    return _doctor_result(result, "B")


def _opencode_discovery(project: Path, source: Path, env: dict[str, str]) -> dict[str, Any]:
    """Run discovery through a private, authenticated OpenCode server."""
    subprocess.run(["git", "init", "-q"], cwd=project, env=env, check=True, timeout=15)
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        address = reservation.getsockname()
    native_env = {
        **env,
        NATIVE_OPT_IN: "1",
        NATIVE_SERVER: f"http://127.0.0.1:{address[1]}",
        "OPENCODE_PASSWORD": secrets.token_hex(24),
    }
    with subprocess.Popen(
        ["opencode", "serve", "--hostname", address[0], "--port", str(address[1])],
        cwd=project,
        env=native_env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        text=True,
        start_new_session=True,
    ) as server:
        try:
            deadline = time.monotonic() + 15
            while server.poll() is None and time.monotonic() < deadline:
                try:
                    with socket.create_connection(address, timeout=0.25):
                        break
                except OSError:
                    time.sleep(0.25)
            else:
                return {"outcome": "blocked", "detail": "isolated OpenCode server failed to start"}

            # The first native request can start asynchronous project indexing.
            result = _check_native(Harness.OPENCODE, project, source, native_env)
            for _ in range(4):
                if result["outcome"] != "fail" or server.poll() is not None:
                    break
                time.sleep(1)
                result = _check_native(Harness.OPENCODE, project, source, native_env)
            return result
        finally:
            kill_process_group(server)
            server.wait(timeout=5)


def _native_discovery(harness: Harness, project: Path, source: Path, env: dict[str, str]) -> dict[str, Any]:
    try:
        if harness == Harness.OPENCODE:
            return _opencode_discovery(project, source, env)
        return _check_native(harness, project, source, env)
    except (OSError, subprocess.SubprocessError) as exc:
        return {"outcome": "fail", "detail": f"native discovery failed ({type(exc).__name__})"}


def _hook_benchmark(env: dict[str, str]) -> dict[str, Any]:
    try:
        runtime = str(Path(env["HOME"]) / ".machineroom")
        result = _call("benchmark_hooks.py", "--runtime", runtime, env=env)
        if result.returncode:
            return {"outcome": "fail", "detail": result.stderr.strip()}
        metrics = json.loads(result.stdout)
        if not isinstance(metrics, dict) or not metrics:
            raise ValueError("benchmark did not report metrics")
        return {"outcome": "measured", "metrics": metrics}
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        return {"outcome": "fail", "detail": f"hook benchmark failed ({type(exc).__name__})"}


def run_canary(source: Path, image: str, pins: dict[str, str], *, benchmark_hooks: bool = False) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="mr-arch-canary-") as directory:
        temp = Path(directory)
        env = {
            "PATH": os.environ["PATH"],
            "HOME": str(temp / "home"),
            "CODEX_HOME": str(temp / "home/.codex"),
            "XDG_CONFIG_HOME": str(temp / "config"),
            "XDG_DATA_HOME": str(temp / "data"),
            "XDG_CACHE_HOME": str(temp / "cache"),
            "XDG_STATE_HOME": str(temp / "state"),
            "XDG_RUNTIME_DIR": str(temp / "run"),
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        binary = source / "bin" / "mr"
        if binary.is_file():
            # Native CLI resolution for tools that read MR_BIN.
            env["MR_BIN"] = str(binary)
        Path(env["CODEX_HOME"]).mkdir(parents=True)
        Path(env["XDG_RUNTIME_DIR"]).mkdir(mode=0o700)
        version = json.loads((source / "package.json").read_text(encoding="utf-8"))["version"]
        # The canary payload is a local git archive with no SHA256SUMS next to it:
        # installing it is an explicit unauthenticated opt-in (12.0.0).
        installed = _mr(
            source,
            "install",
            "--version",
            version,
            "--source",
            str(source),
            "--allow-unauthenticated",
            "--json",
            env=env,
        )
        report: dict[str, Any] = {
            "schema_version": 1,
            "image": image,
            "runtime_version": version,
            "runtime_exit_code": installed.returncode,
            "harnesses": {},
        }
        if installed.returncode:
            report["runtime_error"] = installed.stderr.strip()
        if benchmark_hooks:
            report["hook_benchmark"] = (
                {"outcome": "not_run", "detail": "runtime installation failed"}
                if installed.returncode
                else _hook_benchmark(env)
            )
        for harness, spec in HARNESS_SPECS.items():
            client = _probe_client(spec.binary, pins.get(harness.value), env)
            entry: dict[str, Any] = {
                "client": client,
                "level_a": {"outcome": "not_run"},
                "level_b": {"outcome": "not_run"},
            }
            report["harnesses"][harness.value] = entry
            if installed.returncode or client["outcome"] != "pass":
                continue
            project = temp / harness.value
            project.mkdir()
            linked = _mr(source, "install", "--harness", harness.value, "--repo", str(project), "--json", env=env)
            if linked.returncode:
                entry["level_a"] = {"outcome": "fail", "detail": linked.stderr.strip()}
                continue
            checks = ["--full"] if spec.full_components else []
            doctor = _mr(
                source,
                "doctor",
                "--harness",
                harness.value,
                "--target",
                str(project),
                "--source",
                str(source),
                "--json",
                *checks,
                env=env,
            )
            entry["level_a"] = _doctor_result(doctor, "A")
            if entry["level_a"]["outcome"] != "pass":
                continue
            if harness == Harness.GROK_BUILD:
                # User links are discovered without granting trust to a project.
                linked = _mr(source, "install", "--harness", harness.value, "--user", "--json", env=env)
                if linked.returncode:
                    entry["level_b"] = {"outcome": "fail", "detail": linked.stderr.strip()}
                    continue
                project = temp / "grok-user-discovery"
                project.mkdir()
            entry["level_b"] = _native_discovery(harness, project, source, env)
        passed = not installed.returncode and all(
            entry["level_a"]["outcome"] == entry["level_b"]["outcome"] == "pass"
            for entry in report["harnesses"].values()
        )
        report["outcome"] = "pass" if passed else "fail"
        return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="Extracted checkout archive")
    parser.add_argument("--image", required=True, help="Pulled container digest or local identifier")
    parser.add_argument("--pins", type=Path, help="JSON object of fixed versions, indexed by harness ID")
    parser.add_argument("--benchmark-hooks", action="store_true", help="Record installed hook timings without a gate")
    args = parser.parse_args()
    pins = json.loads(args.pins.read_text(encoding="utf-8")) if args.pins else {}
    if args.pins and set(pins) != {harness.value for harness in HARNESS_SPECS}:
        parser.error("--pins must name each supported harness")
    report = run_canary(args.source.resolve(), args.image, pins, benchmark_hooks=args.benchmark_hooks)
    print(json.dumps(report, indent=2))
    return 0 if report["outcome"] == "pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
