#!/usr/bin/env python3
"""Agregador ci-gate: evalúa needs JSON + required jobs + hold + skips permitidos.

Entrada por entorno:
  NEEDS_JSON    — toJSON(needs)
  REQUIRED_JOBS — nombres de jobs requeridos separados por espacio (obligatorio, no vacío)
  ALLOWED_SKIPS — nombres de jobs separados por espacio cuyo skip es esperado
  HOLD          — "true" para veto por etiqueta hold
  GITHUB_STEP_SUMMARY — si existe, se añade una tabla Markdown job → resultado

Exit 0 solo si todos los jobs requeridos están en success (o skip permitido).
Un REQUIRED_JOBS vacío o ausente falla (fail-closed; H04).
"""

from __future__ import annotations

import json
import os
import sys
from typing import Any


def evaluate(
    needs: dict[str, Any],
    required: set[str],
    allowed_skips: set[str],
    hold: bool,
) -> tuple[int, str]:
    if hold:
        return 1, "ci-gate: hold activo"
    if not required:
        return 1, "ci-gate: REQUIRED_JOBS vacío"
    bad: list[str] = []
    for name in sorted(required):
        info = needs.get(name)
        if info is None:
            bad.append(f"{name}=absent")
            continue
        if not isinstance(info, dict):
            bad.append(f"{name}=unknown")
            continue
        result = info.get("result")
        if result == "success":
            continue
        if result == "skipped" and name in allowed_skips:
            continue
        if result is None:
            bad.append(f"{name}=missing")
        else:
            bad.append(f"{name}={result}")
    if bad:
        return 1, "ci-gate: jobs no success: " + ", ".join(bad)
    return 0, "ci-gate: OK"


_ICONS = {
    "success": "✅",
    "failure": "❌",
    "cancelled": "⛔",
    "skipped": "⏭️",
}


def render_summary(
    needs: dict[str, Any],
    required: set[str],
    allowed_skips: set[str],
    hold: bool,
    verdict_: tuple[int, str],
) -> str:
    """Tabla Markdown para GITHUB_STEP_SUMMARY: un vistazo al estado de cada lane."""
    code, msg = verdict_
    verdict = "✅ ci-gate OK" if code == 0 else "❌ ci-gate bloqueado"
    lines = [f"## {verdict}", "", f"`{msg}`", ""]
    if hold:
        lines += ["> Etiqueta `hold` activa: el merge queda vetado.", ""]
    lines += ["| Job | Resultado | Nota |", "| --- | --- | --- |"]
    for name in sorted(required | set(needs)):
        info = needs.get(name)
        result = info.get("result") if isinstance(info, dict) else None
        label = str(result) if result else "absent"
        icon = _ICONS.get(label, "❔")
        if name not in required:
            note = "informativo"
        elif result == "skipped" and name in allowed_skips:
            note = "skip permitido (no es PASS)"
        elif result == "success":
            note = ""
        else:
            note = "bloquea"
        lines.append(f"| `{name}` | {icon} {label} | {note} |")
    return "\n".join(lines) + "\n"


def write_summary(text: str) -> None:
    path = os.environ.get("GITHUB_STEP_SUMMARY", "")
    if path:
        with open(path, "a", encoding="utf-8") as fh:
            fh.write(text)


def main() -> int:
    hold = os.environ.get("HOLD", "").lower() == "true"
    skips_raw = os.environ.get("ALLOWED_SKIPS", "").strip()
    allowed = {s for s in skips_raw.split() if s}
    required_raw = os.environ.get("REQUIRED_JOBS")
    if required_raw is None:
        print("ci-gate: REQUIRED_JOBS ausente", file=sys.stderr)
        return 1
    required = {s for s in required_raw.split() if s}
    if not required:
        print("ci-gate: REQUIRED_JOBS vacío", file=sys.stderr)
        return 1
    raw = os.environ.get("NEEDS_JSON", "")
    if not raw:
        print("ci-gate: NEEDS_JSON ausente", file=sys.stderr)
        return 1
    try:
        needs = json.loads(raw)
    except json.JSONDecodeError:
        print("ci-gate: NEEDS_JSON inválido", file=sys.stderr)
        return 1
    if not isinstance(needs, dict):
        print("ci-gate: NEEDS_JSON no es objeto", file=sys.stderr)
        return 1
    code, msg = evaluate(needs, required, allowed, hold)
    write_summary(render_summary(needs, required, allowed, hold, (code, msg)))
    if code != 0:
        print(f"::error::{msg}")
    else:
        # Anunciar skips esperados sin llamar PASS al control omitido.
        for name in sorted(allowed):
            if name not in required:
                continue
            info = needs.get(name)
            if info is None or (isinstance(info, dict) and info.get("result") == "skipped"):
                if name == "private-denylist":
                    print("PRIVATE_CHECK_NOT_APPLICABLE_TO_PR")
                else:
                    print(f"ALLOWED_SKIP: {name}")
        print(msg)
    return code


if __name__ == "__main__":
    sys.exit(main())
