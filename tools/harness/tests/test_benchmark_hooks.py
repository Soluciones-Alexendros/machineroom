"""Measure the hooks selected by an installed runtime's configuration."""

from __future__ import annotations

import json
import shlex
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import benchmark_hooks  # noqa: E402


def test_reports_installed_hook_measurement_without_claiming_token_count(tmp_path: Path) -> None:
    hooks = tmp_path / ".cursor" / "hooks"
    hooks.mkdir(parents=True)
    (tmp_path / ".runtime-manifest.json").write_text('{"version":"1.0.0","digest":"fixture"}', encoding="utf-8")
    (hooks / "shell_gate.py").write_text("print('{\"permission\":\"allow\"}')\n", encoding="utf-8")
    (hooks / "session_start.py").write_text("print('{\"additional_context\":\"á\"}')\n", encoding="utf-8")
    config = hooks.parent / "hooks.json"
    commands = {
        event: [{"command": f"python3 {shlex.quote(str(hooks / script))}"}]
        for event, script in [("beforeShellExecution", "shell_gate.py"), ("sessionStart", "session_start.py")]
    }
    config.write_text(json.dumps({"hooks": commands}), encoding="utf-8")

    report = benchmark_hooks.benchmark(tmp_path, sys.executable, 1)
    assert report["session_context_utf8_bytes"] == 2
    assert report["samples"] == 1
    assert report["runtime_digest"] == "fixture"
    shell_p95 = report["shell_gate_p95_ms"]
    assert isinstance(shell_p95, float) and shell_p95 > 0
    assert "tokens" not in report

    commands["sessionStart"][0]["command"] = "python3 /tmp/unmanaged-hook.py"
    config.write_text(json.dumps({"hooks": commands}), encoding="utf-8")
    with pytest.raises(ValueError, match="does not point to the installed"):
        benchmark_hooks.benchmark(tmp_path, sys.executable, 1)
