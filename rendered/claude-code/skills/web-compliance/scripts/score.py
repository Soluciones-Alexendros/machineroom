#!/usr/bin/env python3
"""Scoring de compliance: cobertura, % ponderado por pilar y dictamen.

Tres cifras distintas:
  - cobertura_pct: controles aplicables (no N/A) con resultado definitivo
  - pct_global: media ponderada por peso solo entre pilares con datos
  - dictamen: POSITIVO / PARCIAL / NEGATIVO / SIN DATOS

Entrada: JSON de resultados con la forma:
{
  "target": "https://ejemplo.com",
  "checks": [
    {"id": "ACC-01", "resultado": "PASS|FAIL|WARN|NA|PENDING",
     "evidencia": "...", "accion": "..."}
  ]
}
(Si un check no lleva "id", se resuelve por script_key contra configs/checks.json;
resultados de scripts/audit_page.py se aceptan directamente.)

Uso:
    python3 score.py resultados.json [--config DIR_CONFIGS] [--json salida.json]
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import sys
from dataclasses import dataclass
from typing import Any

logger = logging.getLogger("auditoria360.score")

RESULTADOS_VALIDOS = {"PASS", "FAIL", "WARN", "NA", "PENDING"}
ADVERSOS = frozenset({"FAIL", "WARN"})
# WARN cuenta como incumplimiento parcial a efectos de dictamen


@dataclass(frozen=True)
class _DictamenCtx:
    hallazgos: list[dict[str, Any]]
    por_pilar: dict[str, Any]
    reg_by_id: dict[str, Any]
    mapa: dict[str, Any]
    pct_global: int | None
    cobertura_pct: int | None
    reglas: dict[str, Any]


def _load_json(path: str) -> Any:
    try:
        with open(path, encoding="utf-8") as fh:
            return json.load(fh)
    except OSError as e:
        raise RuntimeError(f"no se pudo leer {path}: {type(e).__name__}: {e}") from e
    except json.JSONDecodeError as e:
        raise RuntimeError(f"JSON inválido en {path}: {e}") from e


def load_configs(
    config_dir: str | None = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    base = config_dir or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "configs")
    checks = _load_json(os.path.join(base, "checks.json"))
    thresholds = _load_json(os.path.join(base, "thresholds.json"))
    return checks, thresholds


def normalizar(resultados: list[dict[str, Any]], registry: dict[str, Any]) -> dict[str, Any]:
    """Devuelve {check_id: resultado} fusionando entradas por id o script_key.

    Dentro de la misma evaluación, FAIL/WARN son sticky: no los borra un
    PENDING, PASS ni NA posterior. La subsanación es otra evaluación con id propio.
    """
    by_key = {c["script_key"]: c["id"] for c in registry["checks"] if c.get("script_key")}
    mapa: dict[str, Any] = {}
    for item in resultados:
        cid = item.get("id") or by_key.get(item.get("script_key"))
        if not cid:
            continue
        estado = (item.get("resultado") or item.get("status") or "PENDING").upper()
        if estado not in RESULTADOS_VALIDOS:
            estado = "PENDING"
        prev = mapa.get(cid)
        if prev and prev["resultado"] in ADVERSOS and estado not in ADVERSOS:
            continue
        mapa[cid] = {
            "id": cid,
            "resultado": estado,
            "evidencia": item.get("evidencia", ""),
            "accion": item.get("accion") or item.get("detalle", ""),
        }
    return mapa


def _pesos_pilar(registry: dict[str, Any], thresholds: dict[str, Any]) -> dict[str, float]:
    """Pesos canónicos desde thresholds.json; fallback al registry de checks."""
    declared = thresholds.get("pilares_peso") or {}
    out: dict[str, float] = {}
    for pid, meta in registry["pilares"].items():
        if pid in declared:
            out[pid] = float(declared[pid])
        else:
            out[pid] = float(meta["peso"])
    return out


def _dictamen_positivo(ctx: _DictamenCtx) -> tuple[bool, str]:
    """Evalúa condiciones de POSITIVO; devuelve (ok, motivo_si_falla)."""
    if ctx.hallazgos:
        ids = ", ".join(h["id"] for h in ctx.hallazgos[:8])
        extra = f" (+{len(ctx.hallazgos) - 8})" if len(ctx.hallazgos) > 8 else ""
        return False, f"{len(ctx.hallazgos)} FAIL/WARN activo(s): {ids}{extra}"

    obligatorios: list[str] = list(ctx.reglas.get("pilares_obligatorios", ["ACC", "TEC", "LEG"]))
    min_pilar: dict[str, int] = dict(ctx.reglas.get("min_pct_pilar", {}))
    faltan_datos = [pid for pid in obligatorios if ctx.por_pilar.get(pid, {}).get("pct") is None]
    if faltan_datos:
        return False, f"pilares obligatorios sin datos: {', '.join(faltan_datos)}"

    incumple = [pid for pid in obligatorios if ctx.por_pilar[pid]["pct"] < min_pilar.get(pid, 0)]
    if incumple:
        detalle = ", ".join(f"{pid}={ctx.por_pilar[pid]['pct']}%" for pid in incumple)
        return False, f"pilares obligatorios bajo umbral: {detalle}"

    # Críticos pendientes en pilares obligatorios o en pilares ya abiertos (con datos).
    scope = set(obligatorios)
    for pid, pinfo in ctx.por_pilar.items():
        if pinfo.get("pct") is not None:
            scope.add(pid)
    crit_pending = [
        cid
        for cid, c in ctx.reg_by_id.items()
        if c.get("severidad") == "Crítico"
        and c["pilar"] in scope
        and ctx.mapa.get(cid, {"resultado": "PENDING"})["resultado"] == "PENDING"
    ]
    if crit_pending:
        return False, f"controles críticos PENDING: {', '.join(crit_pending)}"

    # Cobertura completa del encargo: críticos del alcance ya comprobados arriba.
    # Umbral opcional sobre cobertura_pct del catálogo aplicable (N/A excluido).
    min_cob = ctx.reglas.get("min_cobertura_pct")
    if min_cob is not None and (ctx.cobertura_pct is None or ctx.cobertura_pct < int(min_cob)):
        return False, f"cobertura {ctx.cobertura_pct}% bajo mínimo {min_cob}%"

    min_global = ctx.reglas.get("min_pct_global", 85)
    if ctx.pct_global is None or ctx.pct_global < min_global:
        return False, f"cumplimiento global {ctx.pct_global}% bajo umbral {min_global}%"

    return True, ""


def score(resultados: list[dict[str, Any]], config_dir: str | None = None) -> dict[str, Any]:
    registry, thresholds = load_configs(config_dir)
    mapa = normalizar(resultados, registry)
    reg_by_id = {c["id"]: c for c in registry["checks"]}
    pesos = _pesos_pilar(registry, thresholds)

    pilares: dict[str, Any] = {}
    hallazgos: list[dict[str, Any]] = []
    deuda_horas = 0
    for cid, c in reg_by_id.items():
        r = mapa.get(cid, {"resultado": "PENDING", "evidencia": "", "accion": ""})
        p = pilares.setdefault(c["pilar"], {"pass": 0, "fail": 0, "pending": 0, "na": 0})
        estado = r["resultado"]
        if estado == "PASS":
            p["pass"] += 1
        elif estado == "NA":
            p["na"] += 1
        elif estado == "PENDING":
            p["pending"] += 1
        else:  # FAIL o WARN
            p["fail"] += 1
            horas = c.get("esfuerzo_h") or thresholds["severidad_horas_defecto"].get(c["severidad"], 4)
            deuda_horas += horas
            hallazgos.append(
                {
                    "id": cid,
                    "pilar": c["pilar"],
                    "criterio": c["criterio"],
                    "estandar": c["estandar"],
                    "severidad": c["severidad"],
                    "resultado": estado,
                    "evidencia": r.get("evidencia", ""),
                    "accion": r.get("accion", ""),
                    "esfuerzo_h": horas,
                }
            )

    por_pilar: dict[str, Any] = {}
    weight_sum = 0.0
    weighted_pct = 0.0
    total_aplicables = 0
    total_evaluados = 0
    for pid, p in pilares.items():
        evaluables = p["pass"] + p["fail"]
        aplicables = evaluables + p["pending"]
        total_aplicables += aplicables
        total_evaluados += evaluables
        pct = round(100 * p["pass"] / evaluables) if evaluables else None
        meta = registry["pilares"][pid]
        peso = pesos[pid]
        por_pilar[pid] = {
            "nombre": meta["nombre"],
            "peso": peso,
            "pass": p["pass"],
            "fail": p["fail"],
            "na": p["na"],
            "pending": p["pending"],
            "pct": pct,
            "semaforo": (
                "SIN DATOS"
                if pct is None
                else (
                    "VERDE"
                    if pct >= thresholds["semaforo"]["verde"]
                    else "AMBAR"
                    if pct >= thresholds["semaforo"]["ambar"]
                    else "ROJO"
                )
            ),
        }
        if pct is not None:
            weighted_pct += pct * peso
            weight_sum += peso

    pct_global = round(weighted_pct / weight_sum) if weight_sum else None
    cobertura_pct = round(100 * total_evaluados / total_aplicables) if total_aplicables else None

    reglas = thresholds["dictamen"]["positivo"]
    fails_criticos = [h for h in hallazgos if h["severidad"] == "Crítico" and h["resultado"] == "FAIL"]

    if fails_criticos:
        dictamen = "NEGATIVO"
        motivo = f"{len(fails_criticos)} FAIL crítico(s): " + ", ".join(h["id"] for h in fails_criticos)
    elif pct_global is None and total_evaluados == 0:
        dictamen = "SIN DATOS"
        motivo = "No hay checks evaluables"
    else:
        mapa_full = {cid: mapa.get(cid, {"resultado": "PENDING"}) for cid in reg_by_id}
        ok_pos, motivo_pos = _dictamen_positivo(
            _DictamenCtx(
                hallazgos=hallazgos,
                por_pilar=por_pilar,
                reg_by_id=reg_by_id,
                mapa=mapa_full,
                pct_global=pct_global,
                cobertura_pct=cobertura_pct,
                reglas=reglas,
            )
        )
        if ok_pos:
            dictamen = "POSITIVO"
            motivo = "0 FAIL/WARN, pilares obligatorios con datos y sobre umbral, críticos del encargo evaluados"
        elif pct_global is not None and pct_global >= thresholds["dictamen"]["parcial"]["min_pct_global"]:
            dictamen = "PARCIAL"
            motivo = motivo_pos or f"Global {pct_global}% bajo umbral POSITIVO"
        else:
            dictamen = "NEGATIVO"
            motivo = motivo_pos or f"Cumplimiento global {pct_global}% bajo mínimo"

    sev_orden = {"Crítico": 0, "Alto": 1, "Medio": 2, "Bajo": 3}
    hallazgos.sort(key=lambda h: (sev_orden.get(h["severidad"], 9), h["id"]))

    obligatorios = list(reglas.get("pilares_obligatorios", ["ACC", "TEC", "LEG"]))
    pilares_evaluados = [pid for pid, p in por_pilar.items() if p["pct"] is not None]

    return {
        "target": None,
        "dictamen": dictamen,
        "motivo_dictamen": motivo,
        "pct_global": pct_global,
        "cobertura_pct": cobertura_pct,
        "aplicables": total_aplicables,
        "evaluados": total_evaluados,
        "pilares_obligatorios": obligatorios,
        "pilares_evaluados": pilares_evaluados,
        "pilares": por_pilar,
        "fails_criticos": len(fails_criticos),
        "total_hallazgos": len(hallazgos),
        "deuda_horas_estimada": deuda_horas,
        "pendientes": sum(p["pending"] for p in pilares.values()),
        "hallazgos": hallazgos,
    }


def main(argv: list[str] | None = None) -> int:
    logging.basicConfig(
        stream=sys.stderr,
        level=logging.WARNING,
        format="%(levelname)s %(name)s: %(message)s",
    )
    ap = argparse.ArgumentParser(description="Scoring de compliance Auditoría 360°")
    ap.add_argument("resultados", help="JSON con checks evaluados")
    ap.add_argument("--config", help="Directorio de configs (por defecto ../configs)")
    ap.add_argument("--json", help="Guardar scoring en JSON")
    args = ap.parse_args(argv)

    try:
        data = _load_json(args.resultados)
    except RuntimeError as e:
        logger.error("%s", e)
        print(json.dumps({"error": str(e)}, ensure_ascii=False))
        return 2
    if not isinstance(data, dict):
        logger.error("formato inválido en %s: se esperaba objeto con 'checks'", args.resultados)
        print(
            json.dumps(
                {"error": f"Formato inválido en {args.resultados}: se esperaba objeto con 'checks'"},
                ensure_ascii=False,
            )
        )
        return 2
    try:
        out = score(data.get("checks", []), config_dir=args.config)
    except RuntimeError as e:
        logger.error("%s", e)
        print(json.dumps({"error": str(e)}, ensure_ascii=False))
        return 2
    except (KeyError, TypeError, AttributeError) as e:
        logger.error("configs o resultados inválidos: %s: %s", type(e).__name__, e)
        print(
            json.dumps(
                {"error": f"Datos inválidos: {type(e).__name__}: {e}"},
                ensure_ascii=False,
            )
        )
        return 2
    out["target"] = data.get("target")
    txt = json.dumps(out, ensure_ascii=False, indent=2)
    if args.json:
        try:
            with open(args.json, "w", encoding="utf-8") as fh:
                fh.write(txt)
        except OSError as e:
            logger.error("no se pudo escribir %s: %s: %s", args.json, type(e).__name__, e)
            print(txt)
            return 2
    print(txt)
    return 0


if __name__ == "__main__":
    sys.exit(main())
