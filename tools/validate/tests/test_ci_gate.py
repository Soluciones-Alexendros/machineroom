"""G07+: matriz del agregador ci-gate (fail-closed REQUIRED_JOBS)."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from types import ModuleType

import pytest

GATE = Path(__file__).resolve().parents[1] / "ci_gate.py"
# mutmut 3.4.0 names mutants from the source path (only strips a `src.` prefix).
# The importlib module name must match so trampoline hits map to mutants.
MUTMUT_MODULE = "tools.validate.ci_gate"


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location(MUTMUT_MODULE, GATE)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[MUTMUT_MODULE] = mod
    spec.loader.exec_module(mod)
    return mod


def _needs(**results: str) -> dict[str, dict[str, str]]:
    return {k: {"result": v} for k, v in results.items()}


def test_g07_all_success() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success", b="success"), {"a", "b"}, set(), False)
    assert code == 0
    assert msg == "ci-gate: OK"


def test_g08_failure_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success", b="failure"), {"a", "b"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: b=failure"


def test_g09_cancelled_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="cancelled"), {"a"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: a=cancelled"


def test_g10_expected_skip_ok() -> None:
    mod = _load()
    code, msg = mod.evaluate(
        _needs(a="success", check_bump="skipped"),
        {"a", "check_bump"},
        {"check_bump"},
        False,
    )
    assert code == 0
    assert msg == "ci-gate: OK"


def test_g11_unexpected_skip_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(
        _needs(a="success", hygiene="skipped"),
        {"a", "hygiene"},
        set(),
        False,
    )
    assert code == 1
    assert msg == "ci-gate: jobs no success: hygiene=skipped"


def test_g12_missing_result_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate({"a": {}}, {"a"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: a=missing"


def test_g13_hold_blocks() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), {"a"}, set(), True)
    assert code == 1
    assert msg == "ci-gate: hold activo"


def test_empty_needs_fails_h04() -> None:
    mod = _load()
    code, msg = mod.evaluate({}, {"pipeline"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: pipeline=absent"


def test_empty_required_fails() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), set(), set(), False)
    assert code == 1
    assert msg == "ci-gate: REQUIRED_JOBS vacío"


def test_absent_required_job_fails() -> None:
    mod = _load()
    code, msg = mod.evaluate(_needs(a="success"), {"a", "b"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: b=absent"


def test_extra_needs_ignored() -> None:
    mod = _load()
    code, msg = mod.evaluate(
        _needs(a="success", noise="failure"),
        {"a"},
        set(),
        False,
    )
    assert code == 0
    assert msg == "ci-gate: OK"


def test_evaluate_lists_every_failing_job() -> None:
    mod = _load()
    code, msg = mod.evaluate(
        _needs(a="failure", b="cancelled", c="success"),
        {"a", "b", "c", "d"},
        set(),
        False,
    )
    assert code == 1
    assert msg == "ci-gate: jobs no success: a=failure, b=cancelled, d=absent"


def test_evaluate_unknown_non_dict() -> None:
    mod = _load()
    code, msg = mod.evaluate({"a": "success", "b": ["failure"]}, {"a", "b"}, set(), False)
    assert code == 1
    assert msg == "ci-gate: jobs no success: a=unknown, b=unknown"


def test_cli_announces_private_na(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    needs = _needs(a="success", **{"private-denylist": "skipped"})
    monkeypatch.setenv("NEEDS_JSON", json.dumps(needs))
    monkeypatch.setenv("REQUIRED_JOBS", "a private-denylist")
    monkeypatch.setenv("ALLOWED_SKIPS", "private-denylist")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 0
    captured = capsys.readouterr()
    assert captured.out == "PRIVATE_CHECK_NOT_APPLICABLE_TO_PR\nci-gate: OK\n"
    assert captured.err == ""


def test_cli_required_jobs_absent(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.delenv("REQUIRED_JOBS", raising=False)
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    captured = capsys.readouterr()
    assert captured.err == "ci-gate: REQUIRED_JOBS ausente\n"
    assert captured.out == ""


def test_cli_required_jobs_empty(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.setenv("REQUIRED_JOBS", "   ")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    captured = capsys.readouterr()
    assert captured.err == "ci-gate: REQUIRED_JOBS vacío\n"


def test_cli_invalid_json(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", "{")
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    captured = capsys.readouterr()
    assert captured.err == "ci-gate: NEEDS_JSON inválido\n"


def test_cli_empty_object_fails(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", "{}")
    monkeypatch.setenv("REQUIRED_JOBS", "pipeline")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    captured = capsys.readouterr()
    assert captured.out == "::error::ci-gate: jobs no success: pipeline=absent\n"
    assert captured.err == ""


def test_cli_needs_json_not_object(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", "[]")
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    assert capsys.readouterr().err == "ci-gate: NEEDS_JSON no es objeto\n"


def test_cli_needs_json_absent(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.delenv("NEEDS_JSON", raising=False)
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 1
    assert capsys.readouterr().err == "ci-gate: NEEDS_JSON ausente\n"


def test_cli_hold_true_case_insensitive(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "TRUE")
    assert mod.main() == 1
    assert capsys.readouterr().out == "::error::ci-gate: hold activo\n"


def test_cli_hold_yes_is_not_true(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("HOLD", "yes")
    assert mod.main() == 0
    assert capsys.readouterr().out == "ci-gate: OK\n"


def test_cli_allowed_skip_announcement(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success", hygiene="skipped")))
    monkeypatch.setenv("REQUIRED_JOBS", "a hygiene")
    monkeypatch.setenv("ALLOWED_SKIPS", "hygiene")
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 0
    assert capsys.readouterr().out == "ALLOWED_SKIP: hygiene\nci-gate: OK\n"


def test_cli_empty_allowed_skips_default(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    mod = _load()
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.delenv("ALLOWED_SKIPS", raising=False)
    monkeypatch.setenv("HOLD", "false")
    assert mod.main() == 0
    assert capsys.readouterr().out == "ci-gate: OK\n"


def test_summary_marks_blocking_and_allowed_skips() -> None:
    mod = _load()
    needs = _needs(a="success", b="failure", c="skipped", extra="success")
    text = mod.render_summary(needs, {"a", "b", "c"}, {"c"}, False, (1, "ci-gate: jobs no success: b=failure"))
    assert text.startswith("## ❌ ci-gate bloqueado\n")
    assert "| `a` | ✅ success |  |" in text
    assert "| `b` | ❌ failure | bloquea |" in text
    assert "| `c` | ⏭️ skipped | skip permitido (no es PASS) |" in text
    assert "| `extra` | ✅ success | informativo |" in text
    assert "hold" not in text


def test_summary_reports_absent_and_hold() -> None:
    mod = _load()
    text = mod.render_summary({}, {"a"}, set(), True, (1, "ci-gate: hold activo"))
    assert text.startswith("## ❌ ci-gate bloqueado\n")
    assert "Etiqueta `hold` activa" in text
    assert "| `a` | ❔ absent | bloquea |" in text


def test_summary_ok_and_written_to_step_summary(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    out = tmp_path / "summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(out))
    monkeypatch.setenv("REQUIRED_JOBS", "a")
    monkeypatch.setenv("NEEDS_JSON", json.dumps(_needs(a="success")))
    monkeypatch.delenv("HOLD", raising=False)
    monkeypatch.delenv("ALLOWED_SKIPS", raising=False)
    assert mod.main() == 0
    text = out.read_text(encoding="utf-8")
    assert text.startswith("## ✅ ci-gate OK\n\n`ci-gate: OK`\n")
    assert "| `a` | ✅ success |  |" in text


def test_summary_skipped_without_permission_blocks() -> None:
    mod = _load()
    text = mod.render_summary(_needs(a="skipped"), {"a"}, set(), False, (1, "x"))
    assert "| `a` | ⏭️ skipped | bloquea |" in text
    text = mod.render_summary(_needs(a="weird"), {"a"}, set(), False, (1, "x"))
    assert "| `a` | ❔ weird | bloquea |" in text
