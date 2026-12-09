#!/usr/bin/env python3
"""Valida la secuencia y el índice de ADRs.

Reglas:
1. Cada fichero ``ADR-NNNN-*.md`` tiene un número único (sin duplicados).
2. La secuencia 0001..N no tiene huecos, salvo que el README declare el número
   reservado con una fila ``| ADR-NNNN`` (p. ej. el hueco histórico ADR-0015).
3. Cada fichero existente está enlazado desde ``docs/architecture/decisions/README.md``.
4. El README no enlaza un ADR inexistente (las filas reservadas sin enlace se permiten).

Uso: python3 tools/validate/adr_index.py [--root DIR]
Exit 0 si cumple; 1 si hay fallos.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path(__file__).resolve().parents[2]
ADR_DIR = Path("docs") / "architecture" / "decisions"
FILE_RE = re.compile(r"^ADR-(\d{4})-[a-z0-9.-]+.md$")
RESERVED_RE = re.compile(r"\|\s*ADR-(\d{4})\s*\|")
LINK_RE = re.compile(r"\(\./ADR-([0-9]{4})-[a-z0-9.-]+.md\)")

ERRORS: list[str] = []


def err(msg: str) -> None:
    ERRORS.append(msg)


def run(root: Path) -> int:
    ERRORS.clear()
    adr_dir = root / ADR_DIR
    if not adr_dir.is_dir():
        err(f"falta {ADR_DIR.as_posix()}")
        return 1
    readme = adr_dir / "README.md"
    if not readme.is_file():
        err("falta docs/architecture/decisions/README.md")
        return 1
    readme_text = readme.read_text(encoding="utf-8")

    files: dict[int, Path] = {}
    for path in sorted(adr_dir.glob("ADR-*.md")):
        match = FILE_RE.match(path.name)
        if not match:
            err(f"nombre de ADR inválido: {path.name}")
            continue
        number = int(match.group(1))
        if number in files:
            err(f"número de ADR duplicado: {number:04d} ({files[number].name}, {path.name})")
            continue
        files[number] = path

    reserved = {int(n) for n in RESERVED_RE.findall(readme_text)}
    linked = {int(n) for n in LINK_RE.findall(readme_text)}

    max_number = max(files, default=0)
    for number in range(1, max_number + 1):
        if number not in files and number not in reserved:
            err(f"hueco en la secuencia de ADRs: ADR-{number:04d} sin fichero ni fila reservada")

    for number, path in sorted(files.items()):
        if number not in linked:
            err(f"ADR no enlazado en README.md: {path.name}")
    for number in sorted(linked - files.keys()):
        err(f"README.md enlaza un ADR inexistente: ADR-{number:04d}")

    print(f"errores: {len(ERRORS)}")
    for e in ERRORS:
        print("FAIL", e)
    print("ADR-INDEX:", "OK" if not ERRORS else "CON-FALLOS")
    return 1 if ERRORS else 0


def main() -> int:
    return run(ROOT)


if __name__ == "__main__":
    sys.exit(main())
