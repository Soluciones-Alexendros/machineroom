#!/usr/bin/env python3
"""Validador de spec de skills (Agent Skills + STANDARD.md del repo).

Uso: python3 tools/validate/skill_spec.py [--root DIR]
Exit 0 si todas las skills cumplen; 1 en caso contrario (lista errores).
"""

from __future__ import annotations

import importlib.util
import json
import os
import re
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from types import ModuleType
from typing import Any

try:
    import yaml
except ImportError:
    print("ERROR: PyYAML no instalado. uv sync --frozen")
    sys.exit(1)

ROOT = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path(__file__).resolve().parents[2]
SKILLS = ROOT / "skills"

NAME_RE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?$")
SKILL_TOKEN_RE = re.compile(r"\b((?:plan|local|project|web|role)-[a-z0-9-]+)\b")
ARROW_RE = re.compile(r"→\s*`?((?:plan|local|project|web|role)-[a-z0-9-]+)`?")
H2_RE = re.compile(r"^## (.+?)\s*$", re.M)
PROHIBITED_DIRS = {"agents", "infrastructure", "languages"}
MAX_DESCRIPTION_CHARS = 1024
# Every agent loads every description in every session (docs/STANDARD.md#description-template):
# keep each one short and the whole catalog inside a fixed context budget.
MAX_SKILL_DESCRIPTION_BUDGET = 400
MAX_CATALOG_DESCRIPTION_BUDGET = 5400
DESCRIPTION_CHARS: dict[str, int] = {}
MAX_NAME_CHARS = 64
DOMINIOS = {"plan", "local", "project", "web", "role"}
TIPOS = {"atomic", "orchestrator", "router", "audit"}
REQUIRED_H2 = ("Overview", "When to Use")
FORBIDDEN_H2 = {
    "What it does / Purpose",
    "When to use me / Triggering",
    "Usage",
    "Structure",
}
MAX_BODY_LINES = 500
MAX_BODY_TOKENS = 5000
# Maximum allowed-tools sets by metadata.type (minimum privilege).
# atomic/orchestrator may include Bash when the skill mutates via tools or suites.
ALLOWED_TOOLS_BY_TYPE: dict[str, frozenset[str]] = {
    "audit": frozenset({"Read", "Grep", "Glob"}),
    "atomic": frozenset({"Read", "Write", "Grep", "Glob", "Bash"}),
    "orchestrator": frozenset({"Read", "Grep", "Glob", "Bash", "Write"}),
    "router": frozenset({"Read", "Glob"}),
}
AUDIT_FORBIDDEN_TOOLS = frozenset({"Write", "Bash"})
ERRORS: list[str] = []
TEST_DIR_NAMES = {"tests"}
TEST_FILE_PREFIX = "test_"
_TOOLS_DIR = Path(__file__).resolve().parents[1]
_boot_spec = __import__("importlib.util", fromlist=["util"]).spec_from_file_location(
    "mr_tools_bootstrap",
    _TOOLS_DIR / "_bootstrap.py",
)
if _boot_spec is None or _boot_spec.loader is None:
    raise RuntimeError(f"cannot load {_TOOLS_DIR / '_bootstrap.py'}")
_boot = __import__("importlib.util", fromlist=["util"]).module_from_spec(_boot_spec)
_boot_spec.loader.exec_module(_boot)
_boot.ensure_tools_on_path()
_known_tool_ids_fn: Callable[[], frozenset[str]] | None
try:
    from execution.registry import known_tool_ids as _known_tool_ids_fn
except ImportError:  # pragma: no cover — tools/ always present in repo runs
    _known_tool_ids_fn = None
_REGISTRY_CACHE: dict[str, frozenset[str] | None] = {"ids": None}


def _registry_tool_ids(root: Path) -> frozenset[str]:
    cached = _REGISTRY_CACHE["ids"]
    if cached is not None:
        return cached
    tools_path = root / "tools"
    _boot.ensure_on_path(tools_path)
    if _known_tool_ids_fn is None:
        ERRORS.append("[registry] cannot load tool ids: execution.registry unavailable")
        _REGISTRY_CACHE["ids"] = frozenset()
        return frozenset()
    try:
        ids = _known_tool_ids_fn()
    except Exception as exc:
        ERRORS.append(f"[registry] cannot load tool ids: {exc}")
        ids = frozenset()
    _REGISTRY_CACHE["ids"] = ids
    return ids


def parse_allowed_tools(raw: object) -> set[str] | None:
    if raw is None:
        return None
    if isinstance(raw, list):
        return {str(x).strip() for x in raw if str(x).strip()}
    if not isinstance(raw, str):
        return None
    return {part.strip() for part in raw.replace(",", " ").split() if part.strip()}


def estimate_tokens(text: str) -> int:
    return max(1, len(text) // 4)


# --- New validation functions (WP6) ---

# Description template regex (warn level)
DESC_TEMPLATE_RE = re.compile(
    r"^[^.]+\.\s*Use when\s+.+?\.\s*(Not for|Do not use)\s+.+?→\s*`?(?:plan|local|project|web|role)-[a-z0-9-]+`?\.?$",
    re.IGNORECASE | re.DOTALL,
)


def check_description_template(skill: str, desc: str) -> None:
    """Validate description follows template: [Capability]. Use when [contexts]. Not for [limit] (→ neighbor-skill)."""
    if not DESC_TEMPLATE_RE.match(desc):
        has_use_when = "Use when" in desc
        has_not_for = "Not for" in desc or "Do not use" in desc
        has_arrow = bool(ARROW_RE.search(desc))
        if not (has_use_when and has_not_for and has_arrow):
            err(
                skill,
                "WARN: description no sigue plantilla '[Capability]. Use when [contexts]. Not for [limit] (→ neighbor-skill)'",
            )


def check_keywords_array(skill: str, meta: dict[str, Any]) -> None:
    """Validate metadata.keywords is an array with skill name and 3-5 terms."""
    keywords = meta.get("keywords")
    if keywords is None:
        err(skill, "WARN: metadata.keywords ausente")
        return
    if isinstance(keywords, str):
        err(skill, f"WARN: metadata.keywords debe ser array, no string: {keywords!r}")
        return
    if not isinstance(keywords, list):
        err(skill, f"WARN: metadata.keywords debe ser lista: {type(keywords).__name__}")
        return
    if len(keywords) < 2:
        err(
            skill,
            f"WARN: metadata.keywords debe tener al menos 2 elementos (skill + domain): {keywords!r}",
        )
    if skill not in keywords:
        err(
            skill,
            f"WARN: metadata.keywords debe incluir el nombre del skill: {skill!r}",
        )


def check_cross_refs_in_frontmatter(skill: str, meta: dict[str, Any], names: set[str]) -> None:
    execution = meta.get("execution")
    if execution and execution not in names:
        err(skill, f"metadata.execution apunta a skill inexistente: {execution}")


def check_size_limits(skill: str, text: str) -> None:
    body = text.split("\n---", 1)[-1]
    body_lines = len(body.splitlines())
    if body_lines > MAX_BODY_LINES:
        err(skill, f"cuerpo {body_lines} líneas (> {MAX_BODY_LINES})")
    body_tokens = estimate_tokens(body)
    if body_tokens > MAX_BODY_TOKENS:
        err(skill, f"cuerpo ~{body_tokens} tokens (> {MAX_BODY_TOKENS})")


def err(skill: str, msg: str) -> None:
    ERRORS.append(f"[{skill}] {msg}")


def parse_frontmatter(text: str, skill: str) -> dict[str, object] | None:
    if not text.startswith("---\n"):
        err(skill, "SKILL.md no empieza con '---'")
        return None
    end = text.find("\n---", 4)
    if end == -1:
        err(skill, "frontmatter sin cierre '---'")
        return None
    fm_text = text[4:end]
    try:
        fm = yaml.safe_load(fm_text)
        if not isinstance(fm, dict):
            err(skill, "frontmatter no es un dict YAML válido")
            return None
    except yaml.YAMLError as e:
        err(skill, f"frontmatter YAML inválido: {e}")
        return None
    return fm


def skill_dirs(root: Path) -> list[Path]:
    skills = root / "skills"
    if not skills.is_dir():
        return []
    return sorted(p for p in skills.iterdir() if p.is_dir())


def catalog_names(text: str) -> set[str]:
    return set(SKILL_TOKEN_RE.findall(text))


def git_ls_files(root: Path, rel: str) -> list[str]:
    try:
        r = subprocess.run(
            ["git", "ls-files", rel],
            cwd=root,
            capture_output=True,
            text=True,
            check=False,
        )
    except OSError:
        return []
    if r.returncode != 0:
        return []
    return [line for line in r.stdout.splitlines() if line.strip()]


def is_test_path(path: Path, sdir: Path) -> bool:
    rel = path.relative_to(sdir)
    if any(part in TEST_DIR_NAMES for part in rel.parts):
        return True
    return path.name.startswith(TEST_FILE_PREFIX) or path.name == "conftest.py"


def has_exec_scripts(sdir: Path) -> bool:
    for path in sdir.rglob("*"):
        if not path.is_file():
            continue
        if "__pycache__" in path.parts or ".pytest_cache" in path.parts:
            continue
        if path.suffix not in {".py", ".sh"}:
            continue
        if is_test_path(path, sdir):
            continue
        return True
    return False


def _load_generator() -> ModuleType:
    path = Path(__file__).resolve().parents[1] / "skill-index" / "generate.py"
    spec = importlib.util.spec_from_file_location("skill_index_generate", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def check_catalog(root: Path, names: set[str]) -> None:
    """The only injection point is the SKILL-INDEX marker pair."""
    try:
        gen = _load_generator()
    except RuntimeError as exc:
        ERRORS.append(f"[catalog] {exc}")
        return
    index_path = root / "skill-index.json"
    try:
        index = json.loads(index_path.read_text(encoding="utf-8")) if index_path.is_file() else gen.build_index(root)
    except Exception as exc:
        ERRORS.append(f"[catalog] indice no disponible: {exc}; ejecuta mr validate")
        return
    expected = gen.normalize_catalog(gen.render_table(index))
    for rel in gen.DOC_PATHS:
        path = root / rel
        if not path.is_file():
            ERRORS.append(f"[catalog] falta {rel}")
            continue
        text = path.read_text(encoding="utf-8")
        region = gen.extract_region(text)
        if region is None:
            ERRORS.append(f"[catalog] {rel} sin {gen.START} / {gen.END}")
            continue
        if gen.normalize_catalog(region) != expected:
            ERRORS.append(f"[catalog] {rel} bloque distinto del generador")
        found = catalog_names(region)
        extra = sorted(found - names)
        if extra:
            ERRORS.append(f"[catalog] {rel} token inexistente {extra}")


def check_compatibility(skill: str, fm: dict[str, Any]) -> None:
    raw = str(fm.get("compatibility", ""))
    parts = {part.strip() for part in raw.split(",") if part.strip()}
    if parts != {"grok-build", "claude-code", "codex", "opencode"}:
        err(skill, f"compatibility debe ser grok-build, claude-code, codex, opencode: {raw!r}")


def check_skill_md_locations(root: Path) -> None:
    skip = {".git", ".worktrees", ".venv", "node_modules", "dist", ".cache", ".tmp-agent", "rendered"}
    skills = (root / "skills").resolve()
    for path in root.rglob("SKILL.md"):
        if any(part in skip for part in path.parts):
            continue
        try:
            path.resolve().relative_to(skills)
        except ValueError:
            ERRORS.append(f"[catalog] SKILL.md fuera de skills/: {path.relative_to(root)}")


def check_description(skill: str, desc: str, names: set[str]) -> None:
    if not (1 <= len(desc) <= MAX_DESCRIPTION_CHARS):
        err(skill, f"description len={len(desc)} (1-1024)")
    elif len(desc) > MAX_SKILL_DESCRIPTION_BUDGET:
        err(skill, f"description len={len(desc)} > budget {MAX_SKILL_DESCRIPTION_BUDGET}")
    DESCRIPTION_CHARS[skill] = len(desc)
    if "Use when" not in desc:
        err(skill, "description without 'Use when'")
    if "Not for" not in desc and "Do not use" not in desc:
        err(skill, "description without exclusion clause ('Not for'/'Do not use')")
    for target in ARROW_RE.findall(desc):
        if target not in names:
            err(skill, f"description apunta a skill inexistente: {target}")


FENCED_BLOCK_RE = re.compile(r"^\s*(```|~~~).*?^\s*\1", re.M | re.S)
SKILL_COUNT_RE = re.compile(r"\b(\d+)\s+(?:skills|Skills)\b")
ROLE_TOKEN_RE = re.compile(r"\brole-[a-z0-9-]+\b")
ROLE_ENUM_PATH = Path("tools") / "contracts" / "schemas" / "plan.schema.json"
ROLE_DOCS = ("AGENTS.md", "README.md", "skills/plan-specification/SKILL.md")


def _strip_fences(text: str) -> str:
    return FENCED_BLOCK_RE.sub("", text)


def check_body_arrows(skill: str, body: str, names: set[str]) -> None:
    """Cross-references in prose must point at a catalog skill, not only in description."""
    for target in ARROW_RE.findall(_strip_fences(body)):
        if target not in names:
            err(skill, f"cuerpo apunta a skill inexistente: {target}")


def check_skill_count_claims(root: Path, count: int) -> None:
    """Intro prose that states 'N skills' must match the generator's real count."""
    from_index = _load_generator()
    for rel in from_index.DOC_PATHS:
        path = root / rel
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        head = text.split(from_index.START, 1)[0]
        for match in SKILL_COUNT_RE.finditer(head):
            claimed = int(match.group(1))
            if claimed != count:
                ERRORS.append(f"[catalog] {rel} declara {claimed} skills y el catálogo tiene {count}")


def _role_enum(root: Path) -> set[str]:
    path = root / ROLE_ENUM_PATH
    if not path.is_file():
        return set()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        ERRORS.append(f"[roles] no se puede leer {ROLE_ENUM_PATH}: {exc}")
        return set()
    defs = data.get("$defs") or {}
    found: set[str] = set()

    def walk(node: object) -> None:
        if isinstance(node, dict):
            if isinstance(node.get("enum"), list) and node.get("enum"):
                values = [v for v in node["enum"] if isinstance(v, str) and v.startswith("role-")]
                if values:
                    found.update(values)
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(defs)
    walk(data)
    return found


def check_role_list_coherence(root: Path, names: set[str]) -> None:
    """The role list is one closed set; prose must not invent or keep retired roles."""
    enum = _role_enum(root)
    if not enum:
        ERRORS.append("[roles] plan.schema.json sin enum de roles")
        return
    for rel in ROLE_DOCS:
        path = root / rel
        if not path.is_file():
            continue
        text = _strip_fences(path.read_text(encoding="utf-8"))
        for token in sorted(set(ROLE_TOKEN_RE.findall(text))):
            if token not in enum:
                ERRORS.append(f"[roles] {rel} cita '{token}' fuera del enum de plan.schema.json")
    for role in sorted(enum):
        if role not in names:
            ERRORS.append(f"[roles] plan.schema.json declara '{role}' sin skill en el catálogo")


def check_headings(skill: str, body: str, needs_tools: bool) -> None:
    headings = H2_RE.findall(body)
    for required in REQUIRED_H2:
        if required not in headings:
            err(skill, f"falta H2 '{required}'")
    if needs_tools and "Tools" not in headings:
        err(skill, "missing H2 'Tools' (has executables)")
    for heading in headings:
        if heading in FORBIDDEN_H2 or heading.startswith("Perfil de Este Equipo"):
            err(skill, f"H2 prohibido: {heading}")
    if "sudoers.d" in body:
        err(skill, "SKILL.md no puede documentar sudoers.d")
    # Patrones privados: MACHINEROOM_PRIVATE_PATTERNS (local) o secreto CI HYGIENE_DENYLIST.
    patterns_raw = os.environ.get("MACHINEROOM_PRIVATE_PATTERNS", "").strip()
    for raw in patterns_raw.replace(",", "\n").splitlines():
        pat = raw.strip()
        if not pat:
            continue
        if re.search(pat, body, re.I):
            err(skill, f"SKILL.md coincide con patrón privado configurado ({pat!r})")


def _check_forbidden_layout(skill: str, sdir: Path) -> None:
    for d in PROHIBITED_DIRS:
        if (sdir / d).is_dir():
            err(skill, f"directorio prohibido: {d}/")
    refs = sdir / "references"
    if refs.is_dir():
        for sub in refs.iterdir():
            if sub.is_dir():
                err(skill, f"references/ contiene subdirectorio: {sub.name}/")
    if list(sdir.glob(".archivado*")):
        err(skill, "contiene .archivado*")


def _check_tracked_files(skill: str, root: Path, sdir: Path) -> None:
    rel = str(sdir.relative_to(root))
    for tracked in git_ls_files(root, rel):
        name = Path(tracked).name
        if name in {"LICENSE", "LICENSE.txt"}:
            err(skill, f"fichero {name} por skill (licencia global)")
        if name == "__pycache__" or tracked.endswith(".pyc") or "/__pycache__/" in tracked:
            err(skill, f"residuo rastreado: {tracked}")
        if ".pytest_cache" in tracked:
            err(skill, f"residuo rastreado: {tracked}")


def check_residues(root: Path, sdir: Path) -> None:
    skill = sdir.name
    _check_forbidden_layout(skill, sdir)
    _check_tracked_files(skill, root, sdir)


def check_smoke(sdir: Path) -> None:
    skill = sdir.name
    smoke = sdir / "scripts" / "tests" / "smoke_sh.sh"
    has_scripts = has_exec_scripts(sdir)
    if has_scripts and not smoke.is_file():
        err(skill, "falta scripts/tests/smoke_sh.sh (hay ejecutables)")
    if smoke.is_file() and not has_scripts:
        err(skill, "smoke presente sin ejecutables fuera de tests/")


def check_upstash_modes(sdir: Path) -> None:
    modes = sdir / "modes"
    if not modes.is_dir():
        return
    for mode in modes.iterdir():
        if not mode.is_dir():
            continue
        refs = mode / "references"
        if not refs.is_dir():
            continue
        for sub in refs.iterdir():
            if sub.is_dir():
                err(
                    sdir.name,
                    f"modes/{mode.name}/references/ contiene subdirectorio: {sub.name}/",
                )


def _check_frontmatter_name(skill: str, fm: dict[str, Any], names: set[str]) -> None:
    name = fm.get("name", "")
    if name != skill:
        err(skill, f"name '{name}' != carpeta '{skill}'")
    if not NAME_RE.match(str(name)) or len(str(name)) > MAX_NAME_CHARS:
        err(skill, f"name inválido: '{name}'")

    desc = fm.get("description", "")
    if not isinstance(desc, str):
        err(skill, "description debe ser string")
        desc = ""
    check_description(skill, desc, names)

    if fm.get("license") != "MIT":
        err(skill, "license != MIT")


def _check_execution_link(skill: str, meta: dict[str, Any], root: Path) -> None:
    tipo = meta.get("type", "")
    execution = meta.get("execution")
    tool_ids = _registry_tool_ids(root)
    if execution is not None:
        if not isinstance(execution, str) or not NAME_RE.match(execution):
            err(skill, f"metadata.execution inválido: {execution!r}")
        elif execution not in tool_ids:
            err(skill, f"metadata.execution={execution!r} no existe en registry")
        elif tipo == "audit":
            err(skill, "type audit no puede declarar metadata.execution")
    elif skill in tool_ids:
        err(skill, "skill en registry requiere metadata.execution")


def _check_metadata(skill: str, meta: dict[str, Any], root: Path) -> None:
    required_meta: dict[str, str | None] = {
        "author": None,
        "version": None,
        "domain": None,
        "type": None,
        "language": "en",
    }
    for key, expected in required_meta.items():
        if key not in meta:
            err(skill, f"metadata sin '{key}'")
        elif expected is not None and meta[key] != expected:
            err(skill, f"metadata.{key}='{meta[key]}' expected '{expected}'")

    ver = meta.get("version", "")
    if ver and not SEMVER_RE.match(str(ver)):
        err(skill, f"version no semver X.Y.Z o X.Y.Z-prerelease: '{ver}'")

    dom = meta.get("domain", "")
    if dom and dom not in DOMINIOS:
        err(skill, f"unknown domain: {dom}")

    tipo = meta.get("type", "")
    if tipo and tipo not in TIPOS:
        err(skill, f"unknown type: {tipo} (must be one of: {', '.join(sorted(TIPOS))})")

    _check_execution_link(skill, meta, root)


def _check_allowed_tools(skill: str, fm: dict[str, Any], meta: dict[str, Any]) -> None:
    tipo = str(meta.get("type") or "")
    raw = fm.get("allowed-tools", fm.get("allowed_tools"))
    tools = parse_allowed_tools(raw)
    if tools is None:
        err(skill, "allowed-tools ausente o inválido")
        return
    if not tools:
        err(skill, "allowed-tools vacío")
        return
    if tipo == "audit" and tools & AUDIT_FORBIDDEN_TOOLS:
        err(
            skill,
            f"type audit no puede incluir Write/Bash; got {sorted(tools & AUDIT_FORBIDDEN_TOOLS)}",
        )
    allowed_max = ALLOWED_TOOLS_BY_TYPE.get(tipo)
    if allowed_max is not None:
        extra = tools - allowed_max
        if extra:
            err(skill, f"allowed-tools excede máximo para type={tipo}: {sorted(extra)}")


def _check_no_skill_execution_yaml(skill: str, sdir: Path) -> None:
    if (sdir / "execution.yaml").is_file():
        err(
            skill,
            "execution.yaml bajo skills/ está prohibido; usar tools/execution/registry.yaml",
        )


def _check_body_size(skill: str, text: str) -> str:
    body = text.split("\n---", 1)[-1]
    body_lines = len(body.splitlines())
    if body_lines > MAX_BODY_LINES:
        err(skill, f"cuerpo {body_lines} líneas (> {MAX_BODY_LINES})")
    body_tokens = estimate_tokens(body)
    if body_tokens > MAX_BODY_TOKENS:
        err(skill, f"cuerpo ~{body_tokens} tokens (> {MAX_BODY_TOKENS})")
    return body


def check_skill(root: Path, sdir: Path, names: set[str]) -> None:
    skill = sdir.name
    f = sdir / "SKILL.md"
    if not f.is_file():
        err(skill, "falta SKILL.md")
        return
    text = f.read_text(encoding="utf-8")
    fm = parse_frontmatter(text, skill)
    if fm is None:
        return

    _check_frontmatter_name(skill, fm, names)
    check_compatibility(skill, fm)
    _check_no_skill_execution_yaml(skill, sdir)

    meta = fm.get("metadata", {})
    if not isinstance(meta, dict):
        err(skill, "metadata debe ser un dict")
        return
    _check_metadata(skill, meta, root)
    _check_allowed_tools(skill, fm, meta)

    # WP6: New validations
    check_description_template(skill, str(fm.get("description", "")))
    check_keywords_array(skill, meta)
    check_cross_refs_in_frontmatter(skill, meta, names)
    check_size_limits(skill, text)

    body = _check_body_size(skill, text)
    check_body_arrows(skill, body, names)
    check_headings(skill, body, has_exec_scripts(sdir))
    check_residues(root, sdir)
    check_smoke(sdir)
    check_upstash_modes(sdir)


def main() -> int:
    root = ROOT
    if not SKILLS.is_dir():
        print(f"no existe {SKILLS}")
        return 1
    sdirs = skill_dirs(root)
    names = {p.name for p in sdirs}
    check_catalog(root, names)
    check_skill_count_claims(root, len(names))
    check_role_list_coherence(root, names)
    check_skill_md_locations(root)
    for s in sdirs:
        check_skill(root, s, names)
    total = sum(DESCRIPTION_CHARS.values())
    if total > MAX_CATALOG_DESCRIPTION_BUDGET:
        ERRORS.append(
            f"[catalog] descriptions total {total} chars > budget {MAX_CATALOG_DESCRIPTION_BUDGET}"
        )
    print(f"skills: {len(sdirs)}, description chars: {total}, errores: {len(ERRORS)}")
    for e in ERRORS:
        print("FAIL", e)
    print("SPEC:", "OK" if not ERRORS else "CON-FALLOS")
    return 1 if ERRORS else 0


if __name__ == "__main__":
    sys.exit(main())
