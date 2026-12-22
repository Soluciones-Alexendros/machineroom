#!/usr/bin/env python3

"""scan_orchestrator.py - Orquesta escaneos con validacion cruzada (solo lectura).

Escalones: ClamAV (firmas), rkhunter (rootkits), AIDE (integridad),
debsums (hashes de paquetes), Lynis (auditoria CIS). Ningun escaner emite
veredictos: la entrega separa validados / descartados / indeterminados
(ver references/escaneos.md).

Uso:
  scan_orchestrator.py [--check] [--run] [--json out.json] [--verbose]
Por defecto solo informa disponibilidad (sin ejecutar escaneos).
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import shutil
import subprocess
import sys
from typing import Any

logger = logging.getLogger("seguridad.scan")


def _setup_logging(verbose: bool = False) -> None:
    level = logging.DEBUG if verbose else logging.WARNING
    if not logging.getLogger().handlers:
        logging.basicConfig(level=level, format="%(levelname)s: %(message)s", stream=sys.stderr)
    else:
        logging.getLogger().setLevel(level)


RC_NOT_RUN = 127
# 2 = hay cambios; 3 = además algún paquete no es comprobable.
RC_DEBSUMS_CHANGED = (2, 3)
# AIDE suma 1 (nuevos), 2 (borrados) y 4 (cambiados); de 14 en adelante es un error.
AIDE_MAX_DIFF = 7

SCANNERS = ("clamav", "rkhunter", "aide", "debsums", "lynis")


def which(cmd: str) -> str | None:
    return shutil.which(cmd)


def run_cmd(cmd: str, timeout: int = 300) -> tuple[int, str]:
    try:
        proc = subprocess.run(
            ["bash", "-lc", cmd],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=timeout,
            text=True,
            errors="replace",
            check=False,
            env={**os.environ, "LC_ALL": "C.UTF-8"},
        )
        return proc.returncode, proc.stdout
    except (subprocess.TimeoutExpired, OSError) as exc:
        logger.warning("comando fallo %r: %s", cmd, exc)
        return RC_NOT_RUN, ""


def check_availability() -> dict[str, dict[str, Any]]:
    """Disponibilidad de cada escaner sin ejecutar nada."""
    avail: dict[str, dict[str, Any]] = {}
    avail["clamav"] = {
        "daemon": which("clamdscan") is not None or which("clamscan") is not None,
        "freshclam": which("freshclam") is not None,
    }
    avail["rkhunter"] = {"present": which("rkhunter") is not None}
    avail["aide"] = {"present": which("aide") is not None}
    avail["debsums"] = {"present": which("debsums") is not None}
    avail["lynis"] = {"present": which("lynis") is not None}
    return avail


def _failed(tool: str, rc: int) -> dict[str, Any]:
    """Un escaner que no termino no aporta «sin cambios»."""
    return {"status": "error", "reason": f"{tool} no completo el escaneo (rc={rc}); suele requerir root"}


def scan_clamav() -> dict[str, Any]:
    if which("clamscan") is None and which("clamdscan") is None:
        return {"status": "skip", "reason": "clamscan no instalado"}
    # Solo lectura: `freshclam` descargaría firmas; la versión instalada basta.
    engine = "clamscan" if which("clamscan") else "clamdscan"
    _, sig = run_cmd(f"{engine} --version 2>/dev/null", timeout=60)
    return {
        "status": "ok",
        "signatures": sig.strip() or "desconocido",
        "note": "lanzar clamscan -r -i sobre el objetivo aprobado (R1)",
    }


def scan_rkhunter() -> dict[str, Any]:
    if which("rkhunter") is None:
        return {"status": "skip", "reason": "rkhunter no instalado"}
    rc, out = run_cmd("rkhunter --check --sk --rwo 2>/dev/null", timeout=600)
    warnings = [ln for ln in out.splitlines() if ln.strip()]
    if rc != 0 and not warnings:
        return _failed("rkhunter", rc)
    return {
        "status": "ok" if rc == 0 else "warnings",
        "warnings": len(warnings),
        "sample": warnings[:10],
        "note": "tras upgrades legitimos, --propupd solo en sistema sano",
    }


def _aide_config() -> str:
    """Debian usa /etc/aide/aide.conf; Arch y Fedora, /etc/aide.conf."""
    return "/etc/aide/aide.conf" if os.path.isfile("/etc/aide/aide.conf") else "/etc/aide.conf"


def scan_aide() -> dict[str, Any]:
    if which("aide") is None:
        return {"status": "skip", "reason": "aide no instalado"}
    _, timers = run_cmd("systemctl list-timers --all --no-pager 2>/dev/null | grep -i aide", timeout=15)
    rc, out = run_cmd(f"aide --check --config={_aide_config()} 2>/dev/null", timeout=600)
    if rc > AIDE_MAX_DIFF:
        return {**_failed("aide", rc), "timer": bool(timers.strip())}
    return {
        "status": "ok",
        "timer": bool(timers.strip()),
        "changed_entries": rc != 0,
        "tail": out.strip().splitlines()[-10:] if out.strip() else [],
    }


def scan_debsums() -> dict[str, Any]:
    if which("debsums") is None:
        return {"status": "skip", "reason": "debsums no instalado (Debian/Ubuntu)"}
    # -c lista en stdout los ficheros cambiados; con -s salen por stderr y se perdian.
    rc, out = run_cmd("debsums -c 2>/dev/null", timeout=600)
    if rc != 0 and rc not in RC_DEBSUMS_CHANGED:
        return _failed("debsums", rc)
    mismatches = [ln for ln in out.splitlines() if ln.strip()]
    return {"status": "ok", "mismatches": len(mismatches), "sample": mismatches[:10]}


def scan_lynis() -> dict[str, Any]:
    if which("lynis") is None:
        return {"status": "skip", "reason": "lynis no instalado"}
    rc, out = run_cmd("lynis audit system --quick --no-log 2>/dev/null", timeout=600)
    if not out.strip():
        return _failed("lynis", rc)
    return {
        "status": "ok",
        "tail": out.strip().splitlines()[-20:] if out.strip() else [],
        "note": "suggestions != hallazgos: filtrar por contexto",
    }


def cross_validate(results: dict[str, Any]) -> dict[str, Any]:
    """Validacion cruzada: candidatos que confirma una segunda via.

    Regla: un warning de rkhunter sobre un binario + mismatch de debsums en
    la misma ruta = validado. Cambios AIDE con explicacion (paquete
    actualizado) = descartado pendiente de justificacion humana.
    """
    validated: list[str] = []
    discarded: list[str] = []
    undetermined: list[str] = []
    rk = results.get("rkhunter", {})
    ds = results.get("debsums", {})
    aide = results.get("aide", {})
    if rk.get("warnings"):
        undetermined.append(f"rkhunter: {rk['warnings']} warnings (revisar muestra)")
    if isinstance(ds.get("mismatches"), int) and ds["mismatches"] > 0:
        undetermined.append(f"debsums: {ds['mismatches']} discrepancias (distinguir edicion propia)")
    if aide.get("changed_entries"):
        undetermined.append("aide: Changed entries (todo cambio necesita explicacion)")
    integrity = {name: results.get(name, {}).get("status") for name in ("rkhunter", "aide", "debsums")}
    for name, status in integrity.items():
        if status == "error":
            undetermined.append(f"{name}: no completo el escaneo")
    if not undetermined and not any(status in ("ok", "warnings") for status in integrity.values()):
        undetermined.append("ningun escaner de integridad se ejecuto: no hay conclusion")
    if not undetermined:
        discarded.append("sin candidatos entre los escaneres ejecutados")
    return {
        "validados": validated,
        "descartados": discarded,
        "indeterminados": undetermined,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Orquesta escaneos con validacion cruzada (solo lectura).")
    parser.add_argument("--check", action="store_true", help="Solo disponibilidad (defecto)")
    parser.add_argument(
        "--run",
        action="store_true",
        help="Ejecutar escaneres disponibles (solo lectura)",
    )
    parser.add_argument("--json", default="", help="Fichero JSON de salida")
    parser.add_argument("--verbose", action="store_true", help="Logging verboso a stderr")
    args = parser.parse_args(argv)
    _setup_logging(args.verbose)

    avail = check_availability()
    results: dict[str, Any] = {
        "availability": avail,
        "scans": {},
        "cross_validation": {},
    }
    if args.run:
        results["scans"]["clamav"] = scan_clamav()
        results["scans"]["rkhunter"] = scan_rkhunter()
        results["scans"]["aide"] = scan_aide()
        results["scans"]["debsums"] = scan_debsums()
        results["scans"]["lynis"] = scan_lynis()
        results["cross_validation"] = cross_validate(results["scans"])
        print("Escaneos completados (solo lectura). Veredicto: candidatos, no veredictos.")
    else:
        for name in SCANNERS:
            info = avail.get(name, {})
            print(f"{name}: {info}")

    if args.json:
        try:
            with open(args.json, "w", encoding="utf-8") as fh:
                json.dump(results, fh, indent=2, ensure_ascii=False)
                fh.write("\n")
        except (OSError, TypeError, ValueError) as exc:
            logger.error("no se pudo escribir %r: %s", args.json, exc)
            return 1
        print(f"Guardado en: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
