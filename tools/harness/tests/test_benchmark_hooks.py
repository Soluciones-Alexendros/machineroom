"""Measure the hooks selected by an installed runtime's configuration."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import benchmark_hooks  # noqa: E402


def _write_mr(runtime: Path) -> Path:
    binary = runtime / "bin" / "mr"
    binary.parent.mkdir(parents=True)
    binary.write_text(
        "#!/usr/bin/env python3\n"
        "import json, sys\n"
        "if sys.argv[1:] == ['--help']:\n"
        "    print('Usage: mr')\n"
        "    raise SystemExit(0)\n"
        "hook = sys.argv[2]\n"
        "if hook == 'shell-gate':\n"
        "    print(json.dumps({'permission': 'allow'}))\n"
        "else:\n"
        "    print(json.dumps({'additional_context': 'á'}))\n",
        encoding="utf-8",
    )
    binary.chmod(0o755)
    return binary


def test_reports_installed_hook_measurement_without_claiming_token_count(tmp_path: Path) -> None:
    hooks = tmp_path / ".cursor" / "hooks"
    hooks.mkdir(parents=True)
    (tmp_path / ".runtime-manifest.json").write_text('{"version":"1.0.0","digest":"fixture"}', encoding="utf-8")
    binary = _write_mr(tmp_path)
    config = hooks.parent / "hooks.json"
    commands = {
        "beforeShellExecution": [{"command": f"{binary} hook shell-gate --protocol cursor"}],
        "sessionStart": [{"command": f"{binary} hook session-start --protocol cursor"}],
    }
    config.write_text(json.dumps({"hooks": commands}), encoding="utf-8")

    report = benchmark_hooks.benchmark(tmp_path, 1)
    assert report["session_context_utf8_bytes"] == 2
    assert report["samples"] == 1
    assert report["runtime_digest"] == "fixture"
    shell_p95 = report["shell_gate_p95_ms"]
    assert isinstance(shell_p95, float) and shell_p95 > 0
    assert "tokens" not in report

    commands["sessionStart"][0]["command"] = f"{os.devnull} hook session-start --protocol cursor"
    config.write_text(json.dumps({"hooks": commands}), encoding="utf-8")
    with pytest.raises(ValueError, match="does not point to the installed"):
        benchmark_hooks.benchmark(tmp_path, 1)
