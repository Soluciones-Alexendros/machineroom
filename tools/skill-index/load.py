"""Shared loader for skill-index.json (phase router + intent router)."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from types import ModuleType
from typing import Any

import yaml

INTENT_MAP = Path("tools") / "skill-router" / "intent-map.yaml"
_MISSING = object()
_GENERATE: ModuleType | None = None


def get_generate_module() -> ModuleType:
    """Load tools/skill-index/generate.py once for callers and the CLI shim."""
    global _GENERATE
    if _GENERATE is not None:
        return _GENERATE
    gen_path = Path(__file__).resolve().with_name("generate.py")
    spec = importlib.util.spec_from_file_location("skill_index_generate", gen_path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {gen_path}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    _GENERATE = mod
    return mod


def _stringify(value: Any) -> str:
    """Mirror the native legacy keyword representation of the index."""
    if isinstance(value, str):
        return value
    if isinstance(value, list):
        items = []
        for item in value:
            if isinstance(item, str):
                if "'" in item and '"' not in item:
                    items.append(f'"{item}"')
                else:
                    items.append("'" + item.replace("\\", "\\\\").replace("'", "\\'") + "'")
            else:
                items.append(_stringify(item))
        return "[" + ", ".join(items) + "]"
    if value is None:
        return "None"
    if isinstance(value, bool):
        return "True" if value else "False"
    if isinstance(value, (int, float)):
        return json.dumps(value)
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def _frontmatter(md: Path) -> dict[str, Any] | None:
    try:
        text = md.read_text(encoding="utf-8")
        # Solo cierra un `---` a principio de línea, como en el índice nativo.
        head, closed, _ = text.removeprefix("---\n").partition("\n---")
        data = yaml.safe_load(head) if closed and text.startswith("---\n") else None
    except (OSError, UnicodeDecodeError, yaml.YAMLError):
        return None
    return data if isinstance(data, dict) else None


def _triggers_by_skill(root: Path) -> dict[str, list[str]]:
    path = root / INTENT_MAP
    if not path.is_file():
        return {}
    try:
        data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    except (OSError, yaml.YAMLError):
        return {}
    intents = data.get("intents") if isinstance(data, dict) else None
    result: dict[str, set[str]] = {}
    if isinstance(intents, dict):
        for intent in intents.values():
            if not isinstance(intent, dict):
                continue
            patterns = [item for item in intent.get("patterns") or [] if isinstance(item, str)]
            for skill in intent.get("skills") or []:
                if isinstance(skill, str):
                    result.setdefault(skill, set()).update(patterns)
    return {name: sorted(patterns) for name, patterns in result.items()}


def _index_entry(md: Path, triggers: dict[str, list[str]]) -> dict[str, Any]:
    fm = _frontmatter(md)
    if fm is None:
        raise ValueError(f"{md}: frontmatter YAML ilegible")
    skill_id = md.parent.name
    meta = fm.get("metadata") or {}
    if not isinstance(meta, dict):
        meta = {}
    description = fm.get("description", "")
    if not isinstance(description, str):
        description = ""
    raw_keywords = meta.get("keywords", _MISSING)
    if raw_keywords is _MISSING:
        keywords: list[str] = []
    else:
        keywords = [part.strip() for part in _stringify(raw_keywords).split(",") if part.strip()]
    return {
        "name": fm.get("name", skill_id) if isinstance(fm.get("name"), str) else skill_id,
        "description": description[:1000],
        "domain": meta.get("domain", ""),
        "type": meta.get("type", "atomic"),
        "language": meta.get("language", "en"),
        "keywords": keywords,
        "triggers": triggers.get(skill_id, []),
        "entry": f"skills/{skill_id}/SKILL.md",
        "compatibility": fm.get("compatibility", "cursor, pi"),
    }


def _scan_skills_fallback(root: Path) -> dict[str, Any]:
    """Read the catalog from frontmatter when no native binary is available.

    Produces the same entry shape as the native index (same keys and keyword
    representation), so routing scores identically. It is a read-only scan,
    never a second generator writing `skill-index.json`.
    """
    skills_dir = root / "skills"
    if not skills_dir.is_dir():
        return {"skills": []}
    triggers = _triggers_by_skill(root)
    entries: list[dict[str, Any]] = []
    for md in sorted(skills_dir.glob("*/SKILL.md")):
        try:
            entries.append(_index_entry(md, triggers))
        except ValueError as exc:
            print(f"not_run: {exc}", file=sys.stderr)
    entries.sort(key=lambda entry: str(entry["name"]))
    return {"skills": entries}


def _resolve_index_path(root: Path) -> Path | None:
    """Only ``<repo>/skill-index.json`` — never CWD (avoids foreign-index poison)."""
    path = root / "skill-index.json"
    return path if path.is_file() else None


def load_skill_index(repo: Path | str) -> dict[str, Any]:
    """Load ``<repo>/skill-index.json``; generate if missing; fail loud on errors.

    Generation is delegated to the native runtime. Without a binary the router
    scans the catalog frontmatter and reports ``not_run`` on stderr: it never
    hands the catalog to a second generator that could drift from Rust.

    Does not consult ``./skill-index.json`` from CWD: a foreign working directory must
    not shadow the repo catalog used by workspace-router / skill-router. Generator /
    ``RuntimeError`` failures raise (fail-fast).
    """
    root = Path(repo).resolve()
    index_path = _resolve_index_path(root)
    if index_path is not None:
        return json.loads(index_path.read_text(encoding="utf-8"))

    generate = get_generate_module()
    try:
        generate.ensure_index(root)
    except generate.IndexUnavailableError as exc:
        print(f"not_run: no native runtime for skill-index ({exc}); usando scan de frontmatter", file=sys.stderr)
        return _scan_skills_fallback(root)

    index_path = _resolve_index_path(root)
    if index_path is None:
        return _scan_skills_fallback(root)
    return json.loads(index_path.read_text(encoding="utf-8"))
