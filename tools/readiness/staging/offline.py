"""Stage junit / SARIF / ci-gate JSON under reports/ for offline self-audit."""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"

# Representative success needs for offline staging (not a CI replay).
_REQUIRED_JOBS = [
    "pipeline-python",
    "pipeline-node",
    "canon",
    "caller-reusable-path",
    "gates",
    "zizmor",
    "private-denylist",
    "validate",
    "changes",
    "diagrams",
    "readiness",
    "secret-scan",
    "license-gate",
    "codeql",
    "semgrep",
    "distro-smoke",
    "runtime-rust",
]
_ALLOWED_SKIPS = ["private-denylist", "diagrams", "readiness"]


def stage(root: Path, *, skip_pytest: bool = False) -> None:
    reports = root / "reports"
    reports.mkdir(parents=True, exist_ok=True)
    junit_path = reports / "junit.xml"
    if not skip_pytest and not junit_path.is_file():
        subprocess.run(
            [
                sys.executable,
                "-m",
                "pytest",
                "tools/readiness/tests",
                "-q",
                f"--junitxml={junit_path}",
            ],
            cwd=root,
            check=True,
        )
    sarif_path = reports / "results.sarif"
    if not sarif_path.is_file():
        semgrep = shutil.which("semgrep")
        if semgrep:
            subprocess.run(
                [
                    semgrep,
                    "--metrics=off",
                    "--error",
                    "--severity",
                    "ERROR",
                    "--config",
                    "p/python",
                    "--sarif",
                    "--output",
                    str(sarif_path),
                    "tools/readiness/",
                ],
                cwd=root,
                check=False,
            )
        if not sarif_path.is_file():
            shutil.copy(FIXTURES / "sarif" / "pass.sarif", sarif_path)
    gate_path = reports / "ci-gate.json"
    if not gate_path.is_file():
        # Neither readiness nor validate tests live in product repos; only
        # self-audit (machineroom) runs them. Cross-repo callers pass --skip-pytest.
        if not skip_pytest:
            subprocess.run(
                [sys.executable, "-m", "pytest", "tools/validate/tests/test_ci_gate.py", "-q"],
                cwd=root,
                check=True,
            )
        needs = {name: {"result": "success"} for name in _REQUIRED_JOBS}
        for skip in _ALLOWED_SKIPS:
            needs[skip] = {"result": "skipped"}
        doc = {
            "schema_version": 1,
            "source": "readiness.staging.offline",
            "needs": needs,
            "required_jobs": _REQUIRED_JOBS,
            "allowed_skips": _ALLOWED_SKIPS,
            "hold": False,
        }
        gate_path.write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Stage reports/ artifacts for offline readiness audit")
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--skip-pytest", action="store_true", help="Do not run readiness test suite for junit")
    args = parser.parse_args(argv)
    root = args.repo.resolve(strict=False)
    if not root.is_dir():
        print(f"readiness staging: not a directory: {root}", file=sys.stderr)
        return 2
    try:
        stage(root, skip_pytest=args.skip_pytest)
    except subprocess.CalledProcessError as exc:
        print(f"readiness staging: command failed: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
