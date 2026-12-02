"""Deterministic operator routines over the registered Machineroom operations."""

from __future__ import annotations

import re
import unicodedata

ROUTINES = {
    "diagnosticar": (
        "self_audit",
        "project-machineroom",
        "Diagnosticar el catálogo instalado y comprobar sus enlaces.",
    ),
    "auditar": (
        "repo_scan",
        "project-status",
        "Generar scan.json y scan.md fuera del proyecto y verificar su estructura con el perfil P1.",
    ),
    "preparar": (
        "specify",
        "plan-specification",
        "Preparar una especificación con alcance y casos de prueba verificables.",
    ),
}
HARNESS_BINARIES = {"grok-build": "grok", "codex": "codex", "opencode": "opencode"}


def words(text: str) -> set[str]:
    normalized = unicodedata.normalize("NFKD", text.casefold())
    return set(re.findall(r"[a-z0-9]+", "".join(c for c in normalized if not unicodedata.combining(c))))


def choices(text: str) -> list[str]:
    tokens = words(text)
    found = []
    if tokens & {"instalar", "instalacion", "diagnostica", "diagnosticar", "diagnostico"} and tokens & {
        "agente",
        "grok",
        "codex",
        "opencode",
        "habilidades",
        "skills",
        "machineroom",
    }:
        found.append("diagnosticar")
    if tokens & {"audita", "auditar", "auditoria", "revisa", "revisar"} and tokens & {
        "repositorio",
        "repo",
        "proyecto",
    }:
        found.append("auditar")
    if tokens & {"prepara", "preparar", "planifica", "planificar"} and tokens & {
        "cambio",
        "feature",
        "funcionalidad",
        "pruebas",
        "tests",
    }:
        found.append("preparar")
    return found
