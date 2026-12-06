#!/usr/bin/env python3

"""vulns_check.py - Chequeo de vulnerabilidades apt + snap/flatpak (solo lectura).

Status vocabulary (shared with DoD probes):
  ok            — query completed with pending/security findings
  zero          — query completed with documented empty / up-to-date result
  not_installed — source binary absent
  failed        — query error (non-zero exit that is not a documented zero-result)
  stale         — local/degraded data without known freshness
  not_run       — probe intentionally not executed

Never promotes failed / not_installed / empty-error to ok/zero without evidence.
Uso: vulns_check.py [--json out.json] [--verbose]
"""

from __future__ import annotations

import argparse
import json
import logging
import shutil
import subprocess
import sys
from typing import Any, Callable

logger = logging.getLogger("seguridad.vulns")

PROBE_STATUSES = frozenset({"ok", "zero", "not_installed", "failed", "stale", "not_run"})

# Exit codes each provider documents (or conventionally uses) as "no updates".
# Non-listed non-zero codes are failed.
APT_ZERO_EXIT_CODES = frozenset({0})
SNAP_ZERO_EXIT_CODES = frozenset({0})
FLATPAK_ZERO_EXIT_CODES = frozenset({0})


def _setup_logging(verbose: bool = False) -> None:
    level = logging.DEBUG if verbose else logging.WARNING
    if not logging.getLogger().handlers:
        logging.basicConfig(level=level, format="%(levelname)s: %(message)s", stream=sys.stderr)
    else:
        logging.getLogger().setLevel(level)


def which(cmd: str) -> str | None:
    return shutil.which(cmd)


def run_cmd(cmd: str, timeout: int = 120) -> tuple[int, str]:
    try:
        proc = subprocess.run(
            ["bash", "-lc", cmd],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=timeout,
            text=True,
            check=False,
        )
        return proc.returncode, proc.stdout
    except (subprocess.TimeoutExpired, OSError) as exc:
        logger.warning("comando fallo %r: %s", cmd, exc)
        return 1, ""


def has_network() -> bool:
    _, out = run_cmd("getent hosts security.ubuntu.com 2>/dev/null", timeout=10)
    return bool(out.strip())


def _base(
    status: str,
    *,
    reason: str = "",
    code: int | None = None,
    **extra: Any,
) -> dict[str, Any]:
    if status not in PROBE_STATUSES:
        raise ValueError(f"invalid status: {status}")
    result: dict[str, Any] = {"status": status}
    if reason:
        result["reason"] = reason
    if code is not None:
        result["code"] = code
    result.update(extra)
    return result


def check_apt(
    runner: Callable[[str, int], tuple[int, str]] | None = None,
    which_fn: Callable[[str], str | None] | None = None,
    *,
    stale: bool = False,
) -> dict[str, Any]:
    which_fn = which_fn or which
    runner = runner or run_cmd
    if which_fn("apt") is None:
        return _base("not_installed", reason="apt no disponible")

    code, out = runner(
        "apt list --upgradable 2>/dev/null | grep -vE '^(Listing|Listando)'",
        120,
    )
    lines = [ln for ln in out.splitlines() if ln.strip()]
    sec = [ln for ln in lines if "-security" in ln or "security" in ln.lower()]

    if code not in APT_ZERO_EXIT_CODES and not lines:
        # Non-zero + empty (audit case: (1, "")) is failed, never ok/zero.
        return _base(
            "failed",
            reason="apt query failed",
            code=code,
            upgradable=0,
            security=0,
            sample=[],
        )

    if stale:
        return _base(
            "stale",
            reason="local/degraded apt view; freshness unknown",
            code=code,
            upgradable=len(lines),
            security=len(sec),
            sample=lines[:10],
        )

    if not lines:
        return _base(
            "zero",
            reason="apt up-to-date (empty upgradable list)",
            code=code,
            upgradable=0,
            security=0,
            sample=[],
        )

    return _base(
        "ok",
        reason="apt upgradable packages listed",
        code=code,
        upgradable=len(lines),
        security=len(sec),
        sample=lines[:10],
    )


def check_snap(
    runner: Callable[[str, int], tuple[int, str]] | None = None,
    which_fn: Callable[[str], str | None] | None = None,
    *,
    stale: bool = False,
) -> dict[str, Any]:
    which_fn = which_fn or which
    runner = runner or run_cmd
    if which_fn("snap") is None:
        return _base("not_installed", reason="snap no instalado")

    code, out = runner("snap refresh --list 2>/dev/null", 120)
    lines = [ln for ln in out.splitlines() if ln.strip()]
    # Header-only ("Name Version …") counts as zero pending.
    pending = 0
    if lines:
        body = lines[1:] if len(lines) > 1 else []
        # If first line looks like a header, strip it; else count all.
        if lines[0].lower().startswith("name"):
            pending = len(body)
        else:
            pending = len(lines)

    if code not in SNAP_ZERO_EXIT_CODES and pending == 0 and not lines:
        return _base(
            "failed",
            reason="snap query failed",
            code=code,
            pending=0,
            sample=[],
        )

    if stale:
        return _base(
            "stale",
            reason="local/degraded snap view; freshness unknown",
            code=code,
            pending=pending,
            sample=lines[:10],
        )

    if pending == 0:
        return _base(
            "zero",
            reason="snap up-to-date (no refresh pending)",
            code=code,
            pending=0,
            sample=lines[:10],
        )

    return _base(
        "ok",
        reason="snap refreshes pending",
        code=code,
        pending=pending,
        sample=lines[:10],
    )


def check_flatpak(
    runner: Callable[[str, int], tuple[int, str]] | None = None,
    which_fn: Callable[[str], str | None] | None = None,
    *,
    stale: bool = False,
) -> dict[str, Any]:
    which_fn = which_fn or which
    runner = runner or run_cmd
    if which_fn("flatpak") is None:
        return _base("not_installed", reason="flatpak no instalado")

    code, out = runner("flatpak remote-ls --updates 2>/dev/null", 120)
    lines = [ln for ln in out.splitlines() if ln.strip()]

    if code not in FLATPAK_ZERO_EXIT_CODES and not lines:
        return _base(
            "failed",
            reason="flatpak query failed",
            code=code,
            pending=0,
            sample=[],
        )

    if stale:
        return _base(
            "stale",
            reason="local/degraded flatpak view; freshness unknown",
            code=code,
            pending=len(lines),
            sample=lines[:10],
        )

    if not lines:
        return _base(
            "zero",
            reason="flatpak up-to-date (empty updates list)",
            code=code,
            pending=0,
            sample=[],
        )

    return _base(
        "ok",
        reason="flatpak updates pending",
        code=code,
        pending=len(lines),
        sample=lines[:10],
    )


def coverage_summary(sources: dict[str, Any]) -> dict[str, Any]:
    """Applicable = installed. Responding = ok/zero (successful query)."""
    installed = {
        name: rec
        for name, rec in sources.items()
        if isinstance(rec, dict) and rec.get("status") != "not_installed"
    }
    responding = {
        name: rec
        for name, rec in installed.items()
        if rec.get("status") in {"ok", "zero"}
    }
    stale = {
        name: rec
        for name, rec in installed.items()
        if rec.get("status") == "stale"
    }
    failed = {
        name: rec
        for name, rec in installed.items()
        if rec.get("status") == "failed"
    }

    if not installed:
        level = "insufficient"
        detail = "no applicable package sources installed"
    elif not responding and not stale:
        level = "insufficient"
        detail = "no applicable source returned a successful query"
    elif responding:
        level = "adequate" if len(responding) == len(installed) else "partial"
        detail = f"{len(responding)}/{len(installed)} applicable sources responded"
    else:
        # Only stale responses — coverage exists but freshness unknown.
        level = "degraded"
        detail = "applicable sources returned stale/local data only"

    return {
        "level": level,
        "detail": detail,
        "applicable": sorted(installed),
        "responding": sorted(responding),
        "stale": sorted(stale),
        "failed": sorted(failed),
        "insufficient": level == "insufficient",
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Chequeo de vulnerabilidades apt+snap/flatpak (solo lectura).")
    parser.add_argument("--json", default="", help="Fichero JSON de salida")
    parser.add_argument("--verbose", action="store_true", help="Logging verboso a stderr")
    args = parser.parse_args(argv)
    _setup_logging(args.verbose)

    online = has_network()
    stale = not online
    result: dict[str, Any] = {"network": online, "sources": {}}
    if not online:
        logger.warning("sin red: modo degradado, solo informe local")
        print("AVISO: sin red — modo degradado (solo informe local, sin datos de seguridad frescos)")

    result["sources"]["apt"] = check_apt(stale=stale)
    result["sources"]["snap"] = check_snap(stale=stale)
    result["sources"]["flatpak"] = check_flatpak(stale=stale)

    coverage = coverage_summary(result["sources"])
    total = 0
    for value in result["sources"].values():
        if not isinstance(value, dict):
            continue
        if value.get("status") not in {"ok", "zero", "stale"}:
            continue
        total += int(value.get("security", value.get("pending", 0)) or 0)

    result["summary"] = {
        "pending_security_signals": total,
        "degraded": not online,
        "coverage": coverage,
    }
    if coverage["insufficient"]:
        print(f"vulns: cobertura insuficiente — {coverage['detail']}")
    else:
        print(f"vulns: {total} senales pendientes (degradado={not online}, cobertura={coverage['level']})")

    if args.json:
        try:
            with open(args.json, "w", encoding="utf-8") as fh:
                json.dump(result, fh, indent=2, ensure_ascii=False)
                fh.write("\n")
        except (OSError, TypeError, ValueError) as exc:
            logger.error("no se pudo escribir %r: %s", args.json, exc)
            return 1
        print(f"Guardado en: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
