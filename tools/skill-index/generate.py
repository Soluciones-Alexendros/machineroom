#!/usr/bin/env python3
"""Compatibility shim for the skill catalog artifacts.

The Rust runtime (`mr validate`) is the canonical implementation: it derives
`skill-index.json`, the README/TAXONOMY tables and the registry drift check from
`skills/` plus `package.json` (the only index version source).

This script keeps the historical CLI so existing hooks and docs keep working:

- index write/check/table: delegated to the `mr` binary (never reimplemented).
- `skills/registry.yaml`: rendered here because it is a YAML artifact with its
  own schema, independent from the JSON index.

Without a binary every index operation reports ``not_run`` with the reason and
exits 3. It never falls back to a second generator that could drift from Rust.

`skill-index.json` is a gitignored artifact. `skills/registry.yaml` is committed
and never edited by hand. README.md and docs/TAXONOMY.md carry the same table
between:

    <!-- SKILL-INDEX:START -->
    <!-- SKILL-INDEX:END -->
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import sys

import yaml

START = "<!-- SKILL-INDEX:START -->"
END = "<!-- SKILL-INDEX:END -->"
DOC_PATHS = ("README.md", "docs/TAXONOMY.md")
REGISTRY_PATH = "skills/registry.yaml"
REGISTRY_SCHEMA_VERSION = 1
# Local residue that must never enter a committed registry.
RESIDUE_PARTS = ("__pycache__", ".pytest_cache")
# Missing native runtime: explicit not_run, never a divergent Python generator.
NOT_RUN_EXIT = 3
BINARY_ENV = "MR_BIN"


class IndexUnavailableError(RuntimeError):
    """No native `mr` binary: the index cannot be generated or checked."""


def resolve_binary(root: pathlib.Path | None = None) -> pathlib.Path | None:
    """Native runtime: MR_BIN, the checkout targets, then `mr` on PATH."""
    override = os.environ.get(BINARY_ENV)
    if override:
        path = pathlib.Path(override)
        if path.is_file() and os.access(path, os.X_OK):
            return path
        raise IndexUnavailableError(f"{BINARY_ENV}={override} no es un ejecutable")
    package_root = pathlib.Path(__file__).resolve().parents[2]
    bases = [root or pathlib.Path(".")]
    if package_root not in bases:
        bases.append(package_root)
    for base in bases:
        for profile in ("release", "debug"):
            candidate = base / "runtime" / "target" / profile / "mr"
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return candidate
    found = shutil.which("mr")
    return pathlib.Path(found) if found else None


def _run_native(root: pathlib.Path, args: list[str]) -> subprocess.CompletedProcess[str]:
    binary = resolve_binary(root)
    if binary is None:
        raise IndexUnavailableError(
            "no se encontro el binario 'mr'; compila runtime/ "
            "(cargo build --manifest-path runtime/Cargo.toml --bin mr) o define MR_BIN"
        )
    return subprocess.run(
        [str(binary), "validate", "--root", str(root), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )


def _native_errors(completed: subprocess.CompletedProcess[str]) -> list[str]:
    errors = [line for line in completed.stdout.splitlines() if line.strip()]
    if completed.returncode != 0 and not errors:
        errors = [completed.stderr.strip() or "mr validate fallo sin diagnostico"]
    return errors


def build_index(root: pathlib.Path | None = None) -> dict:
    """Canonical index as produced by the Rust runtime."""
    root = root or pathlib.Path(".")
    completed = _run_native(root, ["--print-index"])
    if completed.returncode != 0:
        message = completed.stderr.strip() or completed.stdout.strip() or "mr validate --print-index fallo"
        raise RuntimeError(message)
    return json.loads(completed.stdout)


def index_json(root: pathlib.Path | None = None) -> str:
    """Canonical `skill-index.json` bytes (pretty JSON + trailing newline)."""
    root = root or pathlib.Path(".")
    completed = _run_native(root, ["--print-index"])
    if completed.returncode != 0:
        message = completed.stderr.strip() or completed.stdout.strip() or "mr validate --print-index fallo"
        raise RuntimeError(message)
    return completed.stdout


def write_index(root: pathlib.Path | None = None) -> pathlib.Path:
    root = root or pathlib.Path(".")
    completed = _run_native(root, ["--write-index"])
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr.strip() or "mr validate --write-index fallo")
    return root / "skill-index.json"


def ensure_index(root: pathlib.Path | None = None) -> dict:
    root = root or pathlib.Path(".")
    path = root / "skill-index.json"
    if not path.is_file():
        write_index(root)
    return json.loads(path.read_text(encoding="utf-8"))


def render_table(index: dict) -> str:
    """Markdown table for one canonical index (formatting only, no scan)."""
    lines = [
        "| Skill | Domain | Description |",
        "| --- | --- | --- |",
    ]
    for skill in index["skills"]:
        desc = " ".join(str(skill.get("description", "")).split()).replace("|", "\\|")
        lines.append(f"| `{skill['name']}` | {skill.get('domain', '')} | {desc} |")
    return "\n".join(lines) + "\n"


def catalog_markdown(root: pathlib.Path | None = None) -> str:
    return render_table(build_index(root))


def normalize_catalog(text: str) -> str:
    """Compare tables ignoring Prettier cell padding, dash width and blank lines."""
    lines: list[str] = []
    for raw in text.strip().splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("|"):
            cells = [cell.strip() for cell in line.strip("|").split("|")]
            if cells and all(set(cell) <= {"-", ":"} and cell for cell in cells):
                cells = ["---" for _ in cells]
            lines.append("| " + " | ".join(cells) + " |")
        else:
            lines.append(line)
    return "\n".join(lines) + "\n"


def extract_region(text: str) -> str | None:
    if START not in text or END not in text:
        return None
    inner = text.split(START, 1)[1].split(END, 1)[0]
    return inner.strip() + "\n"


def frontmatter(md: pathlib.Path) -> dict:
    """Frontmatter of one SKILL.md, or an empty mapping when it is not a mapping."""
    try:
        text = md.read_text(encoding="utf-8")
        # Solo cierra un `---` a principio de línea, como en el índice nativo.
        head, closed, _ = text.removeprefix("---\n").partition("\n---")
        data = yaml.safe_load(head) if closed and text.startswith("---\n") else None
    except (OSError, UnicodeDecodeError, yaml.YAMLError):
        return {}
    return data if isinstance(data, dict) else {}


def registry_keywords(meta: dict) -> list[str]:
    """Keywords as a clean list: the index keeps the legacy stringified form."""
    raw = meta.get("keywords", [])
    if isinstance(raw, str):
        items = raw.split(",")
    elif isinstance(raw, list):
        items = [str(item) for item in raw]
    else:
        items = []
    return [item.strip() for item in items if item.strip()]


def is_residue(rel: str) -> bool:
    """Local residue the gate can produce at run time (gitignored, never registered)."""
    parts = rel.split("/")
    name = parts[-1]
    return (
        any(part in RESIDUE_PARTS or part.startswith(".archivado") for part in parts)
        or name.endswith((".pyc", ".log", ".tmp", ".bak"))
        or (name.startswith("clean-routine-") and name.endswith(".json"))
        or (name.startswith("audit-quick-") and name.endswith(".json"))
        or (name.startswith("proteccion-") and name.endswith((".json", ".zip")))
    )


def skill_files(skill_dir: pathlib.Path) -> list[dict]:
    """Every file of the skill tree, sorted by skill-relative POSIX path."""
    paths = [path for path in skill_dir.rglob("*") if path.is_file()]
    files = []
    for path in sorted(paths, key=lambda item: item.relative_to(skill_dir).as_posix()):
        rel = path.relative_to(skill_dir).as_posix()
        if is_residue(rel):
            continue
        files.append(
            {
                "path": rel,
                "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                "mode": "100755" if path.stat().st_mode & 0o111 else "100644",
            }
        )
    return files


def build_registry(root: pathlib.Path | None = None) -> dict:
    """Registry entries derived from frontmatter plus the real skill trees.

    The registry has its own YAML schema and stays a Python artifact; the JSON
    index is Rust's. Both read the same `SKILL.md` frontmatter.
    """
    root = root or pathlib.Path(".")
    entries = []
    skills_root = root / "skills"
    if skills_root.is_dir():
        for md in sorted(skills_root.glob("*/SKILL.md")):
            fm = frontmatter(md)
            meta = fm.get("metadata") or {}
            if not isinstance(meta, dict):
                meta = {}
            name = fm.get("name", md.parent.name)
            entries.append(
                {
                    "name": name,
                    "version": "" if meta.get("version") is None else str(meta.get("version")),
                    "description": str(fm.get("description", ""))[:1000],
                    "domain": meta.get("domain", ""),
                    "type": meta.get("type", "atomic"),
                    "compatibility": fm.get("compatibility", "cursor, pi"),
                    "keywords": registry_keywords(meta),
                    "entry": f"skills/{md.parent.name}/SKILL.md",
                    "files": skill_files(md.parent),
                }
            )
    entries.sort(key=lambda entry: str(entry["name"]))
    return {"schema_version": REGISTRY_SCHEMA_VERSION, "skills": entries}


def yaml_scalar(value: object) -> str:
    """One YAML scalar that never breaks the surrounding indentation."""
    text = str(value)
    if "\n" in text:
        return json.dumps(text, ensure_ascii=False)
    dumped = yaml.safe_dump(text, allow_unicode=True, width=10**9)
    return dumped[:-5] if dumped.endswith("\n...\n") else dumped.rstrip("\n")


def registry_yaml(root: pathlib.Path | None = None) -> str:
    """Deterministic YAML: fixed key order, skills by name, files by path."""
    registry = build_registry(root)
    lines = [f"schema_version: {REGISTRY_SCHEMA_VERSION}", "skills:"]
    if not registry["skills"]:
        lines = [f"schema_version: {REGISTRY_SCHEMA_VERSION}", "skills: []"]
    for entry in registry["skills"]:
        lines.append(f"  - name: {yaml_scalar(entry['name'])}")
        lines.append(f"    version: {yaml_scalar(entry['version'])}")
        lines.append(f"    description: {yaml_scalar(entry['description'])}")
        lines.append(f"    domain: {yaml_scalar(entry['domain'])}")
        lines.append(f"    type: {yaml_scalar(entry['type'])}")
        lines.append(f"    compatibility: {yaml_scalar(entry['compatibility'])}")
        if entry["keywords"]:
            lines.append("    keywords:")
            lines.extend(f"      - {yaml_scalar(item)}" for item in entry["keywords"])
        else:
            lines.append("    keywords: []")
        lines.append(f"    entry: {yaml_scalar(entry['entry'])}")
        lines.append("    files:")
        for item in entry["files"]:
            lines.append(f"      - path: {yaml_scalar(item['path'])}")
            lines.append(f"        sha256: {yaml_scalar(item['sha256'])}")
            lines.append(f"        mode: {yaml_scalar(item['mode'])}")
    return "\n".join(lines) + "\n"


def canonical_registry(root: pathlib.Path) -> str:
    text = registry_yaml(root)
    if text != registry_yaml(root):
        raise RuntimeError("skill registry generator is not deterministic")
    return text


def registry_errors(root: pathlib.Path) -> list[str]:
    path = root / REGISTRY_PATH
    if not path.is_file():
        return [f"[catalog] registry desincronizado: falta {REGISTRY_PATH}"]
    if path.read_bytes() != canonical_registry(root).encode("utf-8"):
        return [f"[catalog] registry desincronizado: {REGISTRY_PATH} distinto del generador"]
    return []


def write_registry(root: pathlib.Path) -> pathlib.Path:
    path = root / REGISTRY_PATH
    path.write_text(canonical_registry(root), encoding="utf-8")
    return path


def _report(errors: list[str], *, fail: bool) -> int:
    for item in errors:
        print("FAIL" if fail else "WARN", item, file=sys.stderr)
    return 1 if fail and errors else 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Generate skill-index.json and catalog markers via the native runtime")
    ap.add_argument("--root", default=".", help="Repository root")
    ap.add_argument(
        "--check",
        action="store_true",
        help="Write the index and fail if doc markers drift",
    )
    ap.add_argument(
        "--check-existing",
        action="store_true",
        help="Check the on-disk index, registry and doc markers without writing",
    )
    ap.add_argument(
        "--check-registry",
        action="store_true",
        help="Fail if skills/registry.yaml differs from the derived registry (never writes)",
    )
    ap.add_argument("--sync-docs", action="store_true", help="Rewrite marker regions from skills/")
    ap.add_argument(
        "--json",
        action="store_true",
        help="Print canonical index JSON to stdout without writing skill-index.json",
    )
    args = ap.parse_args(argv)
    if args.check_existing and (args.check or args.sync_docs or args.json or args.check_registry):
        ap.error("--check-existing cannot be combined with --check, --sync-docs, --json or --check-registry")
    root = pathlib.Path(args.root)
    if args.check_registry:
        errors = registry_errors(root)
        for item in errors:
            print("FAIL", item, file=sys.stderr)
        if errors:
            return 1
        print(f"Registry OK: {len(build_registry(root)['skills'])} skills")
        return 0
    try:
        if args.json:
            sys.stdout.write(index_json(root))
            return 0
        if args.check_existing:
            completed = _run_native(root, ["--check-index"])
            errors = list(registry_errors(root))
            if completed.returncode != 0:
                errors.extend(_native_errors(completed))
            return _report(errors, fail=True)
        if args.sync_docs:
            completed = _run_native(root, ["--sync-docs"])
            errors = _native_errors(completed)
            write_registry(root)
            if completed.returncode != 0:
                return _report(errors, fail=True)
            print(f"Index OK: {len(build_index(root)['skills'])} skills")
            return 0
        write_index(root)
        write_registry(root)
        completed = _run_native(root, ["--check-index"])
        errors = _native_errors(completed) if completed.returncode != 0 else []
        return _report(errors, fail=args.check)
    except IndexUnavailableError as exc:
        print(f"not_run: {exc}", file=sys.stderr)
        return NOT_RUN_EXIT
    except RuntimeError as exc:
        return _report(str(exc).splitlines(), fail=True)


if __name__ == "__main__":
    raise SystemExit(main())
