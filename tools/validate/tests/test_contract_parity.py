"""Contract SSOT parity: the rule owns the prose, the hook only points at it."""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
from pathlib import Path
from types import ModuleType

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools" / "validate"))

from native_hook import run_hook  # noqa: E402


def _parity() -> ModuleType:
    spec = importlib.util.spec_from_file_location("contract_parity", ROOT / "tools" / "validate" / "contract_parity.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_rule_is_the_ssot() -> None:
    parity = _parity()
    parity.check_source()
    parity.check_rule()
    source = parity.SOURCE.read_text(encoding="utf-8")
    text = parity.RULE.read_text(encoding="utf-8")
    assert "alwaysApply: true" in text
    assert "# Contrato de ejecución de machineroom" in source
    assert source in text


def test_hook_digest_matches_the_rule() -> None:
    parity = _parity()
    parity.check_hook_digest()
    context = parity.hook_payload()["additional_context"]
    assert context.startswith("Machineroom contract")


def test_hook_is_a_pointer_not_a_copy() -> None:
    parity = _parity()
    parity.check_hook_is_a_pointer()


def test_stale_digest_is_detected(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    parity = _parity()
    fake_rule = tmp_path / "machineroom.mdc"
    fake_rule.write_text("---\ndescription: x\nalwaysApply: true\n---\n\n# Otro\n", encoding="utf-8")
    monkeypatch.setattr(parity, "RULE", fake_rule)
    with pytest.raises(parity.ParityError) as caught:
        parity.check_hook_digest()
    assert caught.value.component == "contract"
    assert "stale digest" in caught.value.detail


def test_policy_error_output_is_structured(tmp_path: Path) -> None:
    parity = _parity()
    with pytest.raises(parity.ParityError) as caught:
        parity.hook_payload(tmp_path / "missing-mr")
    assert caught.value.function == "hook_payload"


def test_cli_is_green_and_reports_the_digest() -> None:
    proc = subprocess.run(
        [sys.executable, str(ROOT / "tools" / "validate" / "contract_parity.py")],
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert "contract parity OK" in proc.stdout


def test_hook_payload_is_valid_json_contract() -> None:
    proc = run_hook("session-start", "cursor", "{}", root=ROOT)
    assert proc.returncode == 0, proc.stderr
    payload = json.loads(proc.stdout)
    assert set(payload) == {"additional_context"}
    assert "rule_sha256=" in payload["additional_context"]


@pytest.mark.parametrize(
    ("target", "text", "expected"),
    [
        ("check_source:SOURCE", None, "missing"),
        ("check_source:SOURCE", "---\nx: 1\n---\n", "must not carry client frontmatter"),
        ("check_source:SOURCE", "texto\n", "no longer states run_registered"),
        ("check_rule:RULE", None, "missing"),
        ("check_rule:RULE", "texto\n", "no YAML frontmatter block"),
        ("check_rule:RULE", "---\ndescription: x\n---\n", "must set alwaysApply: true"),
        ("check_rule:RULE", "---\nalwaysApply: true\n---\n", "must declare a description"),
        ("check_rule:RULE", "---\ndescription: x\nalwaysApply: true\n---\n", "does not contain the neutral source"),
        ("check_user_rule_script:USER_RULE_SCRIPT", None, "missing"),
        ("check_user_rule_script:USER_RULE_SCRIPT", "echo\n", "does not reference"),
    ],
)
def test_each_artifact_rule(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, target: str, text: str | None, expected: str
) -> None:
    parity = _parity()
    check, attribute = target.split(":")
    path = tmp_path / "fichero"
    if text is not None:
        path.write_text(text, encoding="utf-8")
    monkeypatch.setattr(parity, attribute, path)
    with pytest.raises(parity.ParityError, match=expected):
        getattr(parity, check)()


@pytest.mark.parametrize(
    ("answer", "expected"),
    [
        (OSError("roto"), "cannot run"),
        (subprocess.CompletedProcess([], 4, "", "mal"), "hook exited 4: mal"),
        (subprocess.CompletedProcess([], 0, "no", ""), "not JSON"),
        (subprocess.CompletedProcess([], 0, "[]", ""), "lacks additional_context"),
    ],
)
def test_each_unusable_hook_answer(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, answer: object, expected: str
) -> None:
    parity = _parity()

    def run(*_args: object, **_kwargs: object) -> object:
        if isinstance(answer, OSError):
            raise answer
        return answer

    monkeypatch.setattr(parity, "run_hook", run)
    with pytest.raises(parity.ParityError, match=expected):
        parity.hook_payload(tmp_path / "mr")


def test_a_hook_that_copies_the_rule_fails(monkeypatch: pytest.MonkeyPatch) -> None:
    parity = _parity()
    contexts = [
        ("sin digest", parity.check_hook_digest, "summary lacks"),
        ("x" * 701, parity.check_hook_is_a_pointer, "701 chars"),
        (
            max(parity.RULE.read_text(encoding="utf-8").splitlines(), key=len).strip()[:700],
            parity.check_hook_is_a_pointer,
            "copies 1 rule line",
        ),
    ]
    for context, check, expected in contexts:
        monkeypatch.setattr(parity, "hook_payload", lambda context=context: {"additional_context": context})
        with pytest.raises(parity.ParityError, match=expected):
            check()


def test_main_separates_failure_from_not_run(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    parity = _parity()
    assert parity.main() == 0
    script = parity.USER_RULE_SCRIPT
    monkeypatch.setattr(parity, "USER_RULE_SCRIPT", tmp_path / "no")
    assert parity.main() == 1
    assert "CONTRACT: FAIL (1)" in capsys.readouterr().err
    monkeypatch.setattr(parity, "USER_RULE_SCRIPT", script)
    for attribute in ("RULE", "SOURCE"):
        monkeypatch.setattr(parity, attribute, tmp_path / "no")
        assert parity.main() == 3
        assert "not_run" in capsys.readouterr().err
