#!/usr/bin/env python3
"""Higiene del árbol: residuos rastreados, secretos y trailing whitespace.

Uso: python3 tools/validate/hygiene.py [--root DIR]
Exit 0 si limpio; 1 si hay fallos o la inspección no pudo completarse.
"""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
from collections import defaultdict
from collections.abc import Iterator
from pathlib import Path
from typing import Literal, NamedTuple
from urllib.parse import unquote

ROOT = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path(__file__).resolve().parents[2]
RESIDUE_NAMES = {"__pycache__", ".pytest_cache"}
RESIDUE_SUFFIXES = {".pyc", ".tmp", ".bak", ".log"}
SECRET_NAMES = {".env", ".pem", ".key"}
TEXT_SUFFIXES = {".md", ".py", ".sh", ".yml", ".yaml", ".json", ".toml"}
SKIP_DIRS = {".git", "node_modules", ".venv", "venv", ".tmp-agent"}
# audit-quick-<YYYYMMDD>-<HHMMSS>.json: salida real de local-maintenance.
AUDIT_QUICK_NAME = re.compile(r"^audit-quick-\d{8}-\d{6}\.json$")
HOST_AUDIT_TOP_KEYS = frozenset({"metadata", "health_score", "findings", "summary"})
HOST_AUDIT_MAX_BYTES = 2_000_000
ENUM_TIMEOUT_SEC = 60.0

Outcome = Literal["clear", "match", "error"]

ERRORS: list[str] = []


class EnumResult(NamedTuple):
    status: Literal["ok", "error"]
    files: list[str]
    reason: str = ""


def _is_git_repo(root: Path) -> bool:
    try:
        r = subprocess.run(
            ["git", "rev-parse", "--is-inside-work-tree"],
            cwd=root,
            capture_output=True,
            text=True,
            check=False,
            timeout=ENUM_TIMEOUT_SEC,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return r.returncode == 0 and r.stdout.strip() == "true"


def enumerate_tracked(root: Path, *, timeout: float = ENUM_TIMEOUT_SEC) -> EnumResult:
    """Lista tracked con git ls-files -z. Error => no limpio."""
    reason = ""
    if not _is_git_repo(root):
        reason = "raiz no es un repositorio Git"
    else:
        try:
            r = subprocess.run(
                ["git", "ls-files", "-z"],
                cwd=root,
                capture_output=True,
                check=False,
                timeout=timeout,
            )
        except FileNotFoundError:
            reason = "git ausente"
        except OSError as exc:
            reason = f"git no ejecutable: {type(exc).__name__}"
        except subprocess.TimeoutExpired:
            reason = "timeout enumerando tracked"
        else:
            if r.returncode != 0:
                reason = f"git ls-files rc={r.returncode}"
            else:
                try:
                    raw = r.stdout.decode("utf-8")
                except UnicodeDecodeError:
                    reason = "salida de git ls-files no UTF-8"
                else:
                    return EnumResult(status="ok", files=[p for p in raw.split("\0") if p])
    return EnumResult(status="error", files=[], reason=reason)


def _is_fixture_path(rel: str) -> bool:
    parts = Path(rel.replace("\\", "/")).parts
    return "fixtures" in parts or "testdata" in parts


def _read_capped(path: Path, max_bytes: int) -> tuple[Literal["ok", "error"], bytes, str]:
    """Lee como máximo max_bytes+1 para distinguir exacto vs exceso sin cargar todo."""
    try:
        with path.open("rb") as handle:
            raw = handle.read(max_bytes + 1)
    except OSError as exc:
        return "error", b"", f"lectura fallida: {type(exc).__name__}"
    if len(raw) > max_bytes:
        return "error", b"", "archivo supera presupuesto de inspección"
    return "ok", raw, ""


def _inspect_host_audit_json(path: Path) -> tuple[Outcome, str]:
    """CLEAR / MATCH / ERROR sin devolver ni imprimir contenido del informe."""
    outcome: Outcome = "clear"
    detail = ""
    if path.is_symlink():
        outcome, detail = "error", "symlink no inspeccionable"
    elif not path.is_file():
        outcome, detail = "error", "tipo no inspeccionable"
    else:
        status, raw, reason = _read_capped(path, HOST_AUDIT_MAX_BYTES)
        if status == "error":
            outcome, detail = "error", reason
        else:
            try:
                data = json.loads(raw.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                data = None
            if isinstance(data, dict) and HOST_AUDIT_TOP_KEYS.issubset(data.keys()):
                meta = data.get("metadata")
                if isinstance(meta, dict) and "hostname" in meta and "kernel" in meta:
                    outcome = "match"
    return outcome, detail


def check_host_reports(root: Path, tracked: list[str]) -> Outcome:
    """Rechaza informes reales / manifiestos de taller rastreados.

    Los mensajes solo incluyen la ruta relativa. Nunca el contenido detectado.
    """
    worst: Outcome = "clear"
    for rel in tracked:
        norm = rel.replace("\\", "/")
        name = Path(norm).name
        if name == "repos-taller.tsv" and not _is_fixture_path(norm):
            ERRORS.append(f"informe de host rastreado: {rel}")
            worst = "match"
            continue
        if AUDIT_QUICK_NAME.match(name) and not _is_fixture_path(norm):
            ERRORS.append(f"informe de host rastreado: {rel}")
            worst = "match"
            continue
        if not norm.endswith(".json") or _is_fixture_path(norm):
            continue
        if "skills/" not in norm and "tools/" not in norm:
            continue
        full = root / rel
        outcome, detail = _inspect_host_audit_json(full)
        if outcome == "match":
            ERRORS.append(f"informe de host rastreado: {rel}")
            worst = "match"
        elif outcome == "error":
            ERRORS.append(f"ERROR inspeccionable: {rel}: {detail}")
            worst = "error"
    return worst


def _canon_source() -> bool:
    return (ROOT / "skills" / "registry.yaml").is_file() and (ROOT / "runtime" / "Cargo.toml").is_file()


def check_tracked(tracked: list[str]) -> Outcome:
    worst: Outcome = "clear"
    for rel in tracked:
        path = Path(rel)
        if path.as_posix() == ".machineroom/status.yaml":
            ERRORS.append("estado local versionado: .machineroom/status.yaml (usa templates/harness/status.yaml)")
            worst = "match"
            continue
        if _canon_source() and (
            path.as_posix() == ".machineroom"
            or path.as_posix().startswith(".machineroom/")
            or path.as_posix() == ".husky"
            or path.as_posix().startswith(".husky/")
        ):
            ERRORS.append(f"residuo de instalación o hook local versionado: {rel}")
            worst = "match"
            continue
        # git lista ficheros, no carpetas: el residuo puede ser cualquier tramo de la ruta.
        if RESIDUE_NAMES.intersection(path.parts) or path.suffix in RESIDUE_SUFFIXES:
            ERRORS.append(f"residuo rastreado: {rel}")
            worst = "match"
        if any(part.startswith(".archivado") for part in path.parts):
            ERRORS.append(f"residuo rastreado: {rel}")
            worst = "match"
        # *.example (p. ej. .env.example) es plantilla versionada, no secreto.
        if path.suffix == ".example":
            continue
        if path.name == ".env" or path.name.startswith(".env.") or path.suffix in SECRET_NAMES:
            ERRORS.append(f"secreto rastreado: {rel}")
            worst = "match"
    return worst


def iter_text_files(root: Path) -> Iterator[Path]:
    for path in root.rglob("*"):
        if path.is_symlink():
            continue
        if not path.is_file():
            continue
        # Relativa: un repo clonado dentro de una carpeta `venv` también se revisa.
        if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
            continue
        if path.suffix in TEXT_SUFFIXES or path.name in {"run-validation.sh"}:
            yield path


def check_trailing(root: Path) -> Outcome:
    worst: Outcome = "clear"
    for path in iter_text_files(root):
        try:
            rel = path.relative_to(root)
        except ValueError:
            continue
        if (
            str(rel).startswith("skills/")
            or str(rel).startswith("tools/")
            or str(rel).startswith("docs/")
            or str(rel).startswith(".github/")
            or path.name == "run-validation.sh"
        ):
            try:
                text = path.read_text(encoding="utf-8", errors="replace")
            except OSError as exc:
                ERRORS.append(f"ERROR lectura trailing: {rel}: {type(exc).__name__}")
                return "error"
            for i, line in enumerate(text.splitlines(), 1):
                if line.endswith(" ") or line.endswith("\t"):
                    ERRORS.append(f"trailing whitespace {rel}:{i}")
                    worst = "match"
                    break
    return worst


def check_duplicate_schemas(root: Path, tracked: list[str]) -> Outcome:
    """Prohíbe esquemas con el mismo basename y distinto ``$id``/contenido.

    Dos ficheros ``*.schema.json`` con el mismo nombre deben describir el mismo
    contrato: mismo ``$id`` y mismo contenido. Así se evita el caso histórico
    ``config/readiness/schemas/result.schema.json`` vs
    ``tools/contracts/schemas/result.schema.json``.
    """
    worst: Outcome = "clear"
    groups: dict[str, list[str]] = defaultdict(list)
    for rel in tracked:
        if rel.replace("\\", "/").endswith(".schema.json"):
            groups[Path(rel).name].append(rel)
    for _name, rels in groups.items():
        if len(rels) < 2:
            continue
        digests: dict[str, str] = {}
        ids: dict[str, str] = {}
        for rel in rels:
            path = root / rel
            try:
                raw = path.read_bytes()
            except OSError as exc:
                ERRORS.append(f"ERROR esquema ilegible {rel}: {type(exc).__name__}")
                worst = "error"
                continue
            digests[rel] = hashlib.sha256(raw).hexdigest()
            try:
                data = json.loads(raw.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                data = None
            ids[rel] = str(data.get("$id", "")) if isinstance(data, dict) else ""
        distinct_ids = set(ids.values())
        distinct_digests = set(digests.values())
        if len(distinct_ids) > 1 or len(distinct_digests) > 1:
            ERRORS.append(
                "esquema duplicado con contrato distinto: "
                + ", ".join(f"{rel} ($id={ids.get(rel) or '?'})" for rel in rels)
            )
            worst = "match"
    return worst


CANONICAL_MARKER = re.compile(r"(?i)\bcanonical\s*:\s*\S+")


def check_duplicate_references(root: Path, tracked: list[str]) -> Outcome:
    """Prohíbe referencias de skills duplicadas por nombre con contenido distinto.

    Dos ``skills/*/references/<basename>.md`` pueden coexistir solo si son
    idénticas o si una declara un puntero canónico (``canonical: <ruta>``) para
    los stubs con una fuente única distinta por diseño.
    """
    worst: Outcome = "clear"
    groups: dict[str, list[str]] = defaultdict(list)
    for rel in tracked:
        norm = rel.replace("\\", "/")
        parts = norm.split("/")
        if len(parts) >= 4 and parts[0] == "skills" and parts[2] == "references" and norm.endswith(".md"):
            groups[parts[-1]].append(rel)
    for _name, rels in groups.items():
        if len(rels) < 2:
            continue
        digests: dict[str, str] = {}
        canonical: dict[str, bool] = {}
        for rel in rels:
            path = root / rel
            try:
                raw = path.read_bytes()
                text = raw.decode("utf-8", errors="replace")
            except OSError as exc:
                ERRORS.append(f"ERROR referencia ilegible {rel}: {type(exc).__name__}")
                worst = "error"
                continue
            digests[rel] = hashlib.sha256(raw).hexdigest()
            canonical[rel] = bool(CANONICAL_MARKER.search(text))
        if len(set(digests.values())) <= 1:
            continue
        if any(canonical.values()):
            continue
        ERRORS.append(
            "referencia duplicada con contenido distinto: "
            + ", ".join(rels)
            + " (unifícalas o declara 'canonical: <ruta>')"
        )
        worst = "match"
    return worst


MARKDOWN_LINK = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
LINK_TITLE = re.compile(r"""\s+(?:"[^"]*"|'[^']*')$""")
RELATIVE_SCHEMES = ("http://", "https://", "mailto:", "tel:", "data:")


def check_relative_links(root: Path, tracked: list[str]) -> Outcome:
    """Falla si un enlace relativo de un Markdown rastreado no resuelve.

    Ignora esquemas absolutos, anclas y enlaces dentro de fixtures/testdata
    (donde pueden ser ejemplos deliberados).
    """
    worst: Outcome = "clear"
    for rel in tracked:
        norm = rel.replace("\\", "/")
        if not norm.endswith(".md") or _is_fixture_path(norm) or norm.startswith("rendered/"):
            continue
        path = root / rel
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            ERRORS.append(f"ERROR enlace ilegible {rel}: {type(exc).__name__}")
            worst = "error"
            continue
        for match in MARKDOWN_LINK.finditer(text):
            target = LINK_TITLE.sub("", match.group(1).strip()).removeprefix("<").removesuffix(">")
            if not target or target.startswith("#") or target.startswith(RELATIVE_SCHEMES):
                continue
            clean = target.split("#", 1)[0].split("?", 1)[0]
            if not clean:
                continue
            clean = unquote(clean)
            # GitHub resuelve `/docs/x.md` desde la raíz del repo, no del sistema.
            base = root if clean.startswith("/") else path.parent
            resolved = (base / clean.lstrip("/")).resolve()
            if not resolved.exists():
                line = text[: match.start()].count("\n") + 1
                ERRORS.append(f"enlace relativo roto {rel}:{line}: {target}")
                worst = "match"
    return worst


DOCUMENTED_BASH = re.compile(r"\bbash\s+([A-Za-z0-9_./-]+\.sh)")


def check_documented_commands(root: Path) -> Outcome:
    """Los comandos ``bash <ruta>.sh`` del README deben existir en el repo."""
    readme = root / "README.md"
    if not readme.is_file():
        return "clear"
    worst: Outcome = "clear"
    try:
        text = readme.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        ERRORS.append(f"ERROR lectura README: {type(exc).__name__}")
        return "error"
    for match in DOCUMENTED_BASH.finditer(text):
        target = match.group(1)
        if target.startswith("/") or "://" in target:
            continue
        if not (root / target).exists():
            line = text[: match.start()].count("\n") + 1
            ERRORS.append(f"comando documentado inexistente README.md:{line}: bash {target}")
            worst = "match"
    return worst


def run_hygiene(root: Path) -> int:
    """Ejecuta controles; limpia estado entre invocaciones (H19)."""
    ERRORS.clear()
    enumerated = enumerate_tracked(root)
    if enumerated.status == "error":
        ERRORS.append(f"ERROR enumeracion: {enumerated.reason}")
        print(f"errores: {len(ERRORS)}")
        for e in ERRORS:
            print("FAIL", e)
        print("HYGIENE: CON-FALLOS")
        return 1
    tracked = enumerated.files
    check_tracked(tracked)
    check_host_reports(root, tracked)
    check_duplicate_schemas(root, tracked)
    check_duplicate_references(root, tracked)
    check_relative_links(root, tracked)
    check_documented_commands(root)
    check_trailing(root)
    print(f"errores: {len(ERRORS)}")
    for e in ERRORS:
        print("FAIL", e)
    print("HYGIENE:", "OK" if not ERRORS else "CON-FALLOS")
    return 1 if ERRORS else 0


def main() -> int:
    return run_hygiene(ROOT)


if __name__ == "__main__":
    sys.exit(main())
