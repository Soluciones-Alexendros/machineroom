#!/usr/bin/env python3
"""Generate skill-index.json, skills/registry.yaml and the marked catalog tables.

skills/ is the only source. skill-index.json is a gitignored artifact.
skills/registry.yaml is committed and never edited by hand: it is the single
generated registry of the catalog (schema documented in docs/TAXONOMY.md).
README.md and docs/TAXONOMY.md carry the same table between:

    <!-- SKILL-INDEX:START -->
    <!-- SKILL-INDEX:END -->
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import sys

import yaml

START = "<!-- SKILL-INDEX:START -->"
END = "<!-- SKILL-INDEX:END -->"
# Fallback only when a root has no package.json (tests/fixtures). The real index
# always takes the product version so it can never lag behind the manifests.
FALLBACK_INDEX_VERSION = "0.0.0"
DOC_PATHS = ("README.md", "docs/TAXONOMY.md")
REGISTRY_PATH = "skills/registry.yaml"
REGISTRY_SCHEMA_VERSION = 1
# Local residue that must never enter a committed registry.
RESIDUE_PARTS = ("__pycache__", ".pytest_cache")


def product_version(root: pathlib.Path) -> str:
    """Versión del producto según package.json (source of truth for the index)."""
    path = root / "package.json"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return FALLBACK_INDEX_VERSION
    version = str(data.get("version", "")).strip()
    return version or FALLBACK_INDEX_VERSION


def build_index(root: pathlib.Path | None = None) -> dict:
    root = root or pathlib.Path(".")
    skills_root = root / "skills"
    triggers_by_skill: dict[str, list[str]] = {}
    intent_map = root / "tools" / "skill-router" / "intent-map.yaml"
    if intent_map.exists():
        intents = (yaml.safe_load(intent_map.read_text(encoding="utf-8")) or {}).get("intents", {})
        for intent in intents.values():
            for skill in intent.get("skills", []):
                triggers_by_skill.setdefault(skill, []).extend(intent.get("patterns", []))

    skills = []
    if skills_root.is_dir():
        for md in sorted(skills_root.glob("*/SKILL.md")):
            text = md.read_text(encoding="utf-8")
            try:
                fm = yaml.safe_load(text.split("---", 2)[1])
            except Exception as exc:
                print(f"skip {md}: {exc}", file=sys.stderr)
                continue
            if not isinstance(fm, dict):
                print(f"skip {md}: frontmatter is not a mapping", file=sys.stderr)
                continue
            meta = fm.get("metadata") or {}
            if not isinstance(meta, dict):
                meta = {}
            name = fm.get("name", md.parent.name)
            keywords = meta.get("keywords", "")
            if not isinstance(keywords, str):
                keywords = str(keywords)
            skills.append(
                {
                    "name": name,
                    "description": str(fm.get("description", ""))[:1000],
                    "domain": meta.get("domain", ""),
                    "type": meta.get("type", "atomic"),
                    "language": meta.get("language", "en"),
                    "keywords": [k.strip() for k in keywords.split(",") if k.strip()],
                    "triggers": sorted(set(triggers_by_skill.get(name, []))),
                    "entry": f"skills/{md.parent.name}/SKILL.md",
                    "compatibility": fm.get("compatibility", "cursor, pi"),
                }
            )
    return {"version": product_version(root), "skills": skills}


def frontmatter(md: pathlib.Path) -> dict:
    """Frontmatter of one SKILL.md, or an empty mapping when it is not a mapping."""
    try:
        data = yaml.safe_load(md.read_text(encoding="utf-8").split("---", 2)[1])
    except (OSError, IndexError, yaml.YAMLError):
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
    """Registry entries derived from frontmatter plus the real skill trees."""
    root = root or pathlib.Path(".")
    entries = []
    for row in build_index(root)["skills"]:
        meta = frontmatter(root / row["entry"]).get("metadata") or {}
        if not isinstance(meta, dict):
            meta = {}
        entries.append(
            {
                "name": row["name"],
                "version": "" if meta.get("version") is None else str(meta.get("version")),
                "description": row["description"],
                "domain": row["domain"],
                "type": row["type"],
                "compatibility": row["compatibility"],
                "keywords": registry_keywords(meta),
                "entry": row["entry"],
                "files": skill_files((root / row["entry"]).parent),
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


def catalog_markdown(root: pathlib.Path) -> str:
    lines = [
        "| Skill | Domain | Description |",
        "| --- | --- | --- |",
    ]
    for skill in build_index(root)["skills"]:
        desc = " ".join(str(skill["description"]).split()).replace("|", "\\|")
        lines.append(f"| `{skill['name']}` | {skill['domain']} | {desc} |")
    return "\n".join(lines) + "\n"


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


def marked_block(root: pathlib.Path) -> str:
    return f"{START}\n{catalog_markdown(root)}{END}\n"


def extract_region(text: str) -> str | None:
    if START not in text or END not in text:
        return None
    inner = text.split(START, 1)[1].split(END, 1)[0]
    return inner.strip() + "\n"


def replace_region(text: str, block: str) -> str:
    if START not in text or END not in text:
        raise ValueError("missing SKILL-INDEX markers")
    pre, rest = text.split(START, 1)
    _, post = rest.split(END, 1)
    return f"{pre}{START}\n{block}{END}{post}"


def region_errors(root: pathlib.Path) -> list[str]:
    expected = normalize_catalog(catalog_markdown(root))
    errors: list[str] = []
    for rel in DOC_PATHS:
        path = root / rel
        if not path.is_file():
            errors.append(f"[catalog] falta {rel}")
            continue
        region = extract_region(path.read_text(encoding="utf-8"))
        if region is None:
            errors.append(f"[catalog] {rel} sin {START} / {END}")
            continue
        if normalize_catalog(region) != expected:
            errors.append(f"[catalog] {rel} bloque distinto del generador")
    return errors


def canonical_index(root: pathlib.Path) -> dict:
    index = build_index(root)
    if index != build_index(root):
        raise RuntimeError("skill index generator is not deterministic")
    return index


def index_json(root: pathlib.Path) -> str:
    return json.dumps(canonical_index(root), indent=2, ensure_ascii=False) + "\n"


def write_index(root: pathlib.Path) -> pathlib.Path:
    path = root / "skill-index.json"
    path.write_text(index_json(root), encoding="utf-8")
    return path


def sync_docs(root: pathlib.Path) -> None:
    block = catalog_markdown(root)
    for rel in DOC_PATHS:
        path = root / rel
        text = path.read_text(encoding="utf-8")
        path.write_text(replace_region(text, block), encoding="utf-8")


def ensure_index(root: pathlib.Path) -> dict:
    path = root / "skill-index.json"
    if not path.is_file():
        write_index(root)
    return json.loads(path.read_text(encoding="utf-8"))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Generate skill-index.json and catalog markers")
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
    if args.json:
        sys.stdout.write(index_json(root))
        return 0
    if not args.check_existing:
        write_index(root)
        write_registry(root)
        if args.sync_docs:
            sync_docs(root)
    errors = region_errors(root)
    if args.check_existing:
        path = root / "skill-index.json"
        if not path.is_file():
            errors.append("[catalog] falta skill-index.json")
        elif path.read_bytes() != index_json(root).encode("utf-8"):
            errors.append("[catalog] skill-index.json distinto del generador")
        errors.extend(registry_errors(root))
    if (args.check or args.check_existing) and errors:
        for item in errors:
            print("FAIL", item, file=sys.stderr)
        return 1
    if errors and not args.sync_docs and not args.check:
        for item in errors:
            print("WARN", item, file=sys.stderr)
    count = len(build_index(root)["skills"])
    print(f"Index OK: {count} skills")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
