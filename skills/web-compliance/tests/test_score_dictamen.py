"""Fase 1A: cobertura, puntuación ponderada, dictamen y evidencia adversa sticky."""

from __future__ import annotations

import importlib.util
import os
import sys
from typing import Any

import pytest

SCRIPTS_DIR = os.path.join(os.path.dirname(__file__), "..", "scripts")


def _load_module(name: str) -> Any:
    path = os.path.join(SCRIPTS_DIR, f"{name}.py")
    spec = importlib.util.spec_from_file_location(f"web_compliance_{name}", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"Could not load module {name} from {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[f"web_compliance_{name}"] = module
    spec.loader.exec_module(module)
    return module


score_mod = _load_module("score")


def _registry() -> dict[str, Any]:
    reg, _ = score_mod.load_configs()
    assert isinstance(reg, dict)
    return reg


def _all_pass() -> list[dict[str, str]]:
    return [{"id": c["id"], "resultado": "PASS"} for c in _registry()["checks"]]


def test_entrada_vacia_sin_datos() -> None:
    sc = score_mod.score([])
    assert sc["dictamen"] == "SIN DATOS"
    assert sc["pct_global"] is None
    assert sc["cobertura_pct"] is None or sc["evaluados"] == 0
    assert sc["pendientes"] == len(_registry()["checks"])


def test_un_solo_pass_incompleto_no_positivo() -> None:
    sc = score_mod.score([{"id": "ACC-01", "resultado": "PASS"}])
    assert sc["dictamen"] != "POSITIVO"
    assert sc["dictamen"] in ("PARCIAL", "NEGATIVO")
    assert "ACC" in sc["pilares_evaluados"]
    assert "TEC" not in sc["pilares_evaluados"] or sc["pilares"]["TEC"]["pct"] is None
    assert sc["cobertura_pct"] is not None
    assert sc["cobertura_pct"] < 100
    assert sc["evaluados"] == 1


def test_pilar_obligatorio_sin_datos_bloquea_positivo() -> None:
    """ACC y TEC con PASS; LEG solo PENDING implícito → incompleto."""
    reg = _registry()
    checks = []
    for c in reg["checks"]:
        if c["pilar"] in ("ACC", "TEC"):
            checks.append({"id": c["id"], "resultado": "PASS"})
    sc = score_mod.score(checks)
    assert sc["dictamen"] != "POSITIVO"
    assert "LEG" not in sc["pilares_evaluados"]
    assert "pilares obligatorios sin datos" in sc["motivo_dictamen"] or "LEG" in sc["motivo_dictamen"]


def test_todo_aplicable_verificado_positivo() -> None:
    sc = score_mod.score(_all_pass())
    assert sc["dictamen"] == "POSITIVO"
    assert sc["pct_global"] == 100
    assert sc["cobertura_pct"] == 100
    assert sc["total_hallazgos"] == 0
    assert set(sc["pilares_obligatorios"]).issubset(set(sc["pilares_evaluados"]))


def test_fail_pending_pass_sticky_impide_positivo() -> None:
    """FAIL → PENDING → PASS del mismo id conserva evidencia adversa."""
    checks = [
        {"id": "ACC-01", "resultado": "FAIL", "evidencia": "alt ausente"},
        {"id": "ACC-01", "resultado": "PENDING"},
        {"id": "ACC-01", "resultado": "PASS"},
    ]
    # Resto del catálogo en PASS para aislar el sticky.
    for c in _registry()["checks"]:
        if c["id"] != "ACC-01":
            checks.append({"id": c["id"], "resultado": "PASS"})
    sc = score_mod.score(checks)
    assert sc["dictamen"] != "POSITIVO"
    assert sc["total_hallazgos"] >= 1
    assert any(h["id"] == "ACC-01" and h["resultado"] == "FAIL" for h in sc["hallazgos"])


@pytest.mark.parametrize(
    "secuencia,esperado",
    [
        (["FAIL", "PASS"], "FAIL"),
        (["FAIL", "PENDING"], "FAIL"),
        (["WARN", "PASS"], "WARN"),
        (["WARN", "PENDING", "PASS"], "WARN"),
        (["FAIL", "WARN"], "WARN"),
        (["WARN", "FAIL"], "FAIL"),
        (["PASS", "FAIL"], "FAIL"),
        (["PENDING", "FAIL", "PASS"], "FAIL"),
        (["PASS", "PASS"], "PASS"),
        (["NA", "PASS"], "PASS"),
    ],
)
def test_permutaciones_estados_duplicados(secuencia: list[str], esperado: str) -> None:
    checks = [{"id": "ACC-01", "resultado": estado} for estado in secuencia]
    reg, _ = score_mod.load_configs()
    mapa = score_mod.normalizar(checks, reg)
    assert mapa["ACC-01"]["resultado"] == esperado


def test_pct_global_usa_pesos_entre_pilares_con_datos() -> None:
    """Solo ACC=100 y TEC=0 → media ponderada 0.3/0.55*100 ≈ 55, no conteo plano."""
    reg = _registry()
    checks = []
    for c in reg["checks"]:
        if c["pilar"] == "ACC":
            checks.append({"id": c["id"], "resultado": "PASS"})
        elif c["pilar"] == "TEC":
            checks.append({"id": c["id"], "resultado": "FAIL"})
        else:
            checks.append({"id": c["id"], "resultado": "NA"})
    sc = score_mod.score(checks)
    # pesos ACC 0.3 TEC 0.25 → (100*0.3 + 0*0.25) / 0.55 ≈ 55
    assert sc["pct_global"] == 55
    assert sc["pilares"]["ACC"]["pct"] == 100
    assert sc["pilares"]["TEC"]["pct"] == 0
    assert sc["cobertura_pct"] == 100  # NA excluidos; ACC+TEC todos evaluados


def test_warn_cuenta_como_hallazgo_y_bloquea_positivo() -> None:
    checks = _all_pass()
    for item in checks:
        if item["id"] == "ACC-01":
            item["resultado"] = "WARN"
            break
    sc = score_mod.score(checks)
    assert sc["dictamen"] != "POSITIVO"
    assert sc["total_hallazgos"] == 1
    assert sc["hallazgos"][0]["resultado"] == "WARN"


def test_tres_cifras_presentes_en_salida() -> None:
    sc = score_mod.score(_all_pass())
    assert "cobertura_pct" in sc
    assert "pct_global" in sc
    assert "dictamen" in sc
    assert sc["cobertura_pct"] != sc["dictamen"]
