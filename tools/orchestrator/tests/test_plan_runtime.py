"""The coexistence bridge selects only an explicit native worker."""

import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import plan_runtime  # noqa: E402


def test_bridge_rejects_an_executable_script_as_the_worker(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    worker = tmp_path / "mr"
    worker.write_text("#!/bin/sh\nexit 0\n")
    worker.chmod(0o700)
    monkeypatch.delenv("MR_CORE", raising=False)
    monkeypatch.setenv("MR_PLAN_CORE", str(worker))

    with pytest.raises(ValueError, match="ELF binary"):
        plan_runtime.command("__plan-worker")

    monkeypatch.setenv("MR_CORE", "py")
    assert plan_runtime.worker() is None
