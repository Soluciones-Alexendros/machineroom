#!/usr/bin/env python3

"""forense_collector.py - Recetas de forense-logs.md a cronologia JSON (solo lectura).

Recetas: auth (SSH/login sospechoso), sudo (uso de privilegios),
apparmor (denegaciones AVC), watch-key (clave auditd), pid (cronologia de
PID/binario), timeline (todo lo anterior ordenado por timestamp).
Reglas: hora del sistema primero, distinguir ruido de senal, nunca concluir
intrusion con un solo evento, guardar evidencia con timestamp.
Uso: forense_collector.py RECIPE [--since TXT] [--pid N] [--key CLAVE] [--json out.json]
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import re
import shlex
import shutil
import subprocess
import sys
from datetime import UTC, datetime
from typing import Any

logger = logging.getLogger("seguridad.forense")

# Ventanas que entiende `ausearch -ts`: una palabra clave o fecha (y hora).
AUSEARCH_WINDOW = re.compile(
    r"now|recent|this-hour|boot|today|yesterday|this-week|week-ago|this-month|this-year|checkpoint"
    r"|\d{1,2}/\d{1,2}/\d{2}( \d{2}:\d{2}(:\d{2})?)?|\d{2}:\d{2}(:\d{2})?"
)

RECIPES = ("auth", "sudo", "apparmor", "watch-key", "pid", "timeline")


def _setup_logging(verbose: bool = False) -> None:
    level = logging.DEBUG if verbose else logging.WARNING
    if not logging.getLogger().handlers:
        logging.basicConfig(level=level, format="%(levelname)s: %(message)s", stream=sys.stderr)
    else:
        logging.getLogger().setLevel(level)


def which(cmd: str) -> str | None:
    return shutil.which(cmd)


def run_cmd(cmd: str, timeout: int = 120) -> str:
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
        return proc.stdout
    except (subprocess.TimeoutExpired, OSError):
        return ""


def utcnow() -> str:
    return datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def _events(output: str, source: str, limit: int, dated: bool = False) -> list[dict[str, Any]]:
    """Una entrada por línea; si hay más de `limit`, conserva las últimas y lo dice."""
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    events = [
        {"ts": line.split()[0] if dated else "", "source": source, "summary": line[:300]} for line in lines[-limit:]
    ]
    if len(lines) > limit:
        events.append({"ts": "", "source": source, "summary": f"recortado: {len(lines) - limit} lineas anteriores"})
    return events


def _journal(match: str, since: str) -> str:
    """Journal con fecha ISO: se ordena bien y no depende del idioma."""
    if which("journalctl") is None:
        return ""
    return run_cmd(f"journalctl -q -o short-iso {match} --since {shlex.quote(since)} --no-pager 2>/dev/null")


def _matching(output: str, pattern: str) -> str:
    return "\n".join(line for line in output.splitlines() if re.search(pattern, line, re.IGNORECASE))


def _ausearch(query: str, since: str) -> tuple[str, list[dict[str, Any]]]:
    """Salida de ausearch, o el motivo por el que no se pudo consultar."""
    if which("ausearch") is None:
        return "", [{"ts": "", "source": "ausearch", "summary": "ausearch no disponible"}]
    if not AUSEARCH_WINDOW.fullmatch(since):
        summary = f"ausearch no admite la ventana {since!r}: usar today, recent o MM/DD/AA"
        return "", [{"ts": "", "source": "ausearch", "summary": summary}]
    return run_cmd(f"ausearch {query} -ts {since} 2>/dev/null"), []


def collect_auth(since: str) -> list[dict[str, Any]]:
    # Desde OpenSSH 9.8 los intentos los registra sshd-session, no sshd.
    out = _journal("_COMM=sshd _COMM=sshd-session _COMM=sshd-auth", since)
    events = _events(_matching(out, "failed|accepted|invalid user"), "journalctl:sshd", 50, dated=True)
    return events + _events(run_cmd("last -n 20 -f /var/log/wtmp 2>/dev/null"), "last:wtmp", 20)


def collect_sudo(since: str) -> list[dict[str, Any]]:
    return _events(_matching(_journal("_COMM=sudo", since), "COMMAND|user"), "journalctl:sudo", 50, dated=True)


def collect_apparmor(since: str) -> list[dict[str, Any]]:
    out, problem = _ausearch("-m avc", since)
    return problem or _events(_matching(out, 'apparmor="DENIED"'), "ausearch:avc", 30)


def collect_watch_key(key: str, since: str) -> list[dict[str, Any]]:
    out, problem = _ausearch(f"-k {shlex.quote(key)}", since)
    return problem or _events(out, f"ausearch:{key}", 30)


def collect_pid(pid: str, since: str) -> list[dict[str, Any]]:
    out, problem = _ausearch(f"-p {shlex.quote(pid)}", since)
    events = problem or _events(out, f"ausearch:pid:{pid}", 20)
    return events + _events(_journal(shlex.quote(f"_PID={pid}"), since), f"journalctl:pid:{pid}", 20, dated=True)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Recetas forenses a cronologia JSON (solo lectura).")
    parser.add_argument("recipe", choices=list(RECIPES), help="Receta de forense-logs.md")
    parser.add_argument("--since", default="today", help="Ventana temporal (defecto today)")
    parser.add_argument("--pid", default="", help="PID para receta pid")
    parser.add_argument("--key", default="identity", help="Clave auditd para receta watch-key")
    parser.add_argument("--json", default="", help="Fichero JSON de salida")
    parser.add_argument("--verbose", action="store_true", help="Logging verboso a stderr")
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    _setup_logging(args.verbose)

    clock = run_cmd("timedatectl 2>/dev/null | head -5").strip()
    events: list[dict[str, Any]] = []
    if args.recipe in ("auth", "timeline"):
        events += collect_auth("24 hours ago" if args.since == "today" else args.since)
    if args.recipe in ("sudo", "timeline"):
        events += collect_sudo("today" if args.since == "today" else args.since)
    if args.recipe in ("apparmor", "timeline"):
        events += collect_apparmor(args.since)
    if args.recipe == "watch-key":
        events += collect_watch_key(args.key, args.since)
    if args.recipe == "pid":
        if not re.fullmatch(r"[1-9][0-9]*", args.pid):
            print("receta pid requiere --pid N", file=sys.stderr)
            return 2
        events += collect_pid(args.pid, "today" if args.since == "today" else args.since)
    events.sort(key=lambda e: (e.get("ts") or "", e.get("source") or ""))

    result = {
        "collected_at": utcnow(),
        "system_clock": clock,
        "recipe": args.recipe,
        "events": events,
        "note": "candidatos, no veredicto: buscar la cadena login->sudo->proceso->escritura",
    }
    print(f"forense: receta={args.recipe} eventos={len(events)}")
    if args.json:
        try:
            with open(args.json, "w", encoding="utf-8") as fh:
                json.dump(result, fh, indent=2, ensure_ascii=False)
                fh.write("\n")
        except (OSError, TypeError, ValueError) as exc:
            logger.error("no se pudo escribir %r: %s", args.json, exc)
            return 1
        print(f"Evidencia guardada en: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
