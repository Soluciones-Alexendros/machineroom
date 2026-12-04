"""Check client availability and Machineroom level A in an isolated runtime."""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from harness.installer import HARNESS_SPECS

ROOT = Path(__file__).resolve().parents[2]
VERSION = re.compile(r"\bv?(\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?)\b")


def _call(script: str, *args: str, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(ROOT / "tools/harness" / script), *args],
        capture_output=True,
        text=True,
        check=False,
        env=env,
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


def run_canary(source: Path, image: str, pins: dict[str, str]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="mr-arch-canary-") as directory:
        temp = Path(directory)
        env = {
            "PATH": os.environ["PATH"],
            "HOME": str(temp / "home"),
            "XDG_CONFIG_HOME": str(temp / "config"),
            "XDG_DATA_HOME": str(temp / "data"),
            "XDG_CACHE_HOME": str(temp / "cache"),
            "XDG_STATE_HOME": str(temp / "state"),
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        version = json.loads((source / "package.json").read_text(encoding="utf-8"))["version"]
        installed = _call(
            "installer_cli.py", "runtime-install", "--version", version, "--source", str(source), "--json", env=env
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
        for harness, spec in HARNESS_SPECS.items():
            client = _probe_client(spec.binary, pins.get(harness.value), env)
            entry: dict[str, Any] = {"client": client, "level_a": {"outcome": "not_run"}}
            report["harnesses"][harness.value] = entry
            if installed.returncode or client["outcome"] != "pass":
                continue
            project = temp / harness.value
            project.mkdir()
            linked = _call(
                "installer_cli.py", "harness-install", "--harness", harness.value, "--repo", str(project), env=env
            )
            if linked.returncode:
                entry["level_a"] = {"outcome": "fail", "detail": linked.stderr.strip()}
                continue
            checks = ["--full"] if spec.full_components else []
            doctor = _call(
                "doctor.py",
                "--harness",
                harness.value,
                "--target",
                str(project),
                "--source",
                str(ROOT),
                "--json",
                *checks,
                env=env,
            )
            entry["level_a"] = {
                "outcome": "pass" if doctor.returncode == 0 else "fail",
                "exit_code": doctor.returncode,
                "report": json.loads(doctor.stdout) if doctor.stdout.strip() else {"error": doctor.stderr.strip()},
            }
        passed = not installed.returncode and all(
            entry["level_a"]["outcome"] == "pass" for entry in report["harnesses"].values()
        )
        report["outcome"] = "pass" if passed else "fail"
        return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="Extracted checkout archive")
    parser.add_argument("--image", required=True, help="Pulled container digest or local identifier")
    parser.add_argument("--pins", type=Path, help="JSON object of fixed versions, indexed by harness ID")
    args = parser.parse_args()
    pins = json.loads(args.pins.read_text(encoding="utf-8")) if args.pins else {}
    if args.pins and set(pins) != {harness.value for harness in HARNESS_SPECS}:
        parser.error("--pins must name each supported harness")
    report = run_canary(args.source.resolve(), args.image, pins)
    print(json.dumps(report, indent=2))
    return 0 if report["outcome"] == "pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
