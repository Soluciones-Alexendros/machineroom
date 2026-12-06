"""CLI routine selector — separate from skill-router precedence."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from operator_routines import ROUTINES, choices  # noqa: E402


def test_choices_keeps_generic_audit_and_prepare():
    assert choices("audita el repositorio") == ["auditar"]
    assert choices("prepara un cambio con pruebas") == ["preparar"]
    assert choices("quiero instalar las habilidades en Pi") == ["diagnosticar"]


def test_choices_still_fires_on_specialized_wording():
    """The CLI selector stays generic; specialization is the router's job."""
    assert choices("audita la accesibilidad de este repositorio") == ["auditar"]
    assert choices("revisa la arquitectura de este repo") == ["auditar"]


def test_choices_compound_returns_both_routines():
    assert choices("audita el proyecto y prepara un cambio con pruebas") == ["auditar", "preparar"]


def test_operator_cli_plan_uses_choices_not_router(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys):
    cli_path = ROOT / "tools" / "operator_cli.py"
    spec = importlib.util.spec_from_file_location("operator_cli_under_test", cli_path)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    # Avoid executing registry side effects beyond import; load module then stub plan helpers.
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)

    monkeypatch.setattr(
        mod,
        "plan",
        lambda text, harness, routine, repo: {
            "intention": text,
            "harness": harness,
            "routine": routine,
            "repo": str(repo),
            "skill": ROUTINES[routine][1],
        },
    )
    monkeypatch.setattr(mod.shutil, "which", lambda _name: "/bin/true")
    monkeypatch.setattr(
        sys,
        "argv",
        ["operator_cli.py", "plan", "audita el repositorio", "--repo", str(tmp_path)],
    )
    assert mod.main() == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload["routine"] == "auditar"
    assert payload["skill"] == "project-status"
