"""G07+: matriz del agregador ci-gate (fail-closed REQUIRED_JOBS)."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from types import ModuleType

import pytest

GATE = Path(__file__).resolve().parents[1] / "ci_gate.py"


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("ci_gate_mod", GATE)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["ci_gate_mod"] = mod
    spec.loader.exec_module(mod)
    return mod


def _needs(**results: str) -> dict[str, dict[str, str]]:
    return {k: {"result": v} for k, v in results.items()}


def test_g07_all_success() -> None:
    mod = _load()
    code, _ = mod.evaluate(_needs(a="success", b="success"), {"a", "b"}, set(), False)
    assert code == 0


def test_g08_failure_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success", b="failure"), {"a", "b"}, set(), False)
    assert code == 1
    assert "b=failure" in msg


def test_g09_cancelled_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="cancelled"), {"a"}, set(), False)
    assert code == 1
    assert "cancelled" in msg


def test_g10_expected_skip_ok() -> None:
    mod = _load()
    code, _ = mod.evaluate(
        _needs(a="success", check_bump="skipped"),
        {"a", "check_bump"},
        {"check_bump"},
        False,
    )
    assert code == 0


def test_g11_unexpected_skip_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(
        _needs(a="success", hygiene="skipped"),
        {"a", "hygiene"},
        set(),
        False,
    )
    assert code == 1
    assert "hygiene=skipped" in msg


def test_g12_missing_result_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate({"a": {}}, {"a"}, set(), False)
    assert code == 1
    assert "missing" in msg


def test_g13_hold_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), {"a"}, set(), True)
    assert code == 1
    assert "hold" in msg


def test_empty_needs_fails_h04() -> None:
    mod = _load()
    code, msg = mod.evaluate({}, {"pipeline"}, set(), False)
    assert code == 1
    assert "absent" in msg


def test_empty_required_fails() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), set(), set(), False)
    assert code == 1
    assert "REQUIRED_JOBS vacío" in msg


def test_absent_required_job_fails() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), {"a", "b"}, set(), False)
    assert code == 1
    assert "b=absent" in msg


def test_extra_needs_ignored() -> None:
    mod = _load()
    code, _ = mod.evaluate(
        _needs(a="success", noise="failure"),
        {"a"},
        set(),
        False,
    )
    assert code == 0


def test_cli_announces_private_na(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    needs = _needs(a="success", **{"private-denylist": "skipped"})
    monkeypatch.setenv("NEEDS_JSON", json.dumps(needs))
    monkeypatch.setenv("REQUIRED_JOBS", "a private-denylist")
    monkeypatch.setenv("ALLOWED_SKIPS", "private-denylist")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 0
    out = capsys.readouterr().out
    assert "PRIVATE_CHECK_NOT_APPLICABLE_TO_PR" in out


def test_cli_required_jobs_absent(monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.delenv("REQUIRED_JOBS", raising=False)
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1


def test_cli_required_jobs_empty(monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.setenv("REQUIRED_JOBS", "   ")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1


def test_cli_invalid_json(monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", "{")
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1


def test_cli_empty_object_fails(monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", "{}")
    monkeypatch.setenv("REQUIRED_JOBS", "pipeline")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
