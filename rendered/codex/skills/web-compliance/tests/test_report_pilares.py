"""Fase 6: dictamen report names evaluated pillars."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from types import ModuleType

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"


def _load(name: str) -> ModuleType:
    path = SCRIPTS / f"{name}.py"
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_report_names_pilares_evaluados() -> None:
    report = _load("report")
    md = report.render(
        {
            "target": "https://example.test",
            "dictamen": "PARCIAL",
            "motivo_dictamen": "cobertura incompleta",
            "pct_global": 80,
            "cobertura_pct": 50,
            "fails_criticos": 0,
            "total_hallazgos": 0,
            "pendientes": 2,
            "deuda_horas_estimada": 0,
            "pilares_evaluados": ["ACC", "TEC"],
            "pilares_obligatorios": ["ACC", "TEC", "LEG"],
            "pilares": {
                "ACC": {
                    "nombre": "Accesibilidad",
                    "pass": 1,
                    "fail": 0,
                    "na": 0,
                    "pending": 0,
                    "pct": 100,
                    "semaforo": "VERDE",
                },
                "TEC": {
                    "nombre": "Técnico",
                    "pass": 0,
                    "fail": 1,
                    "na": 0,
                    "pending": 0,
                    "pct": 0,
                    "semaforo": "ROJO",
                },
                "LEG": {
                    "nombre": "Legal",
                    "pass": 0,
                    "fail": 0,
                    "na": 0,
                    "pending": 1,
                    "pct": None,
                    "semaforo": "SIN DATOS",
                },
            },
            "hallazgos": [],
        }
    )
    assert "pilares evaluados: ACC, TEC" in md
    assert "obligatorios: ACC, TEC, LEG" in md
    assert "Dictamen: PARCIAL" in md
