#!/usr/bin/env python3
"""Valida el registro único de perfiles de agente (``agents/``) y su salida generada.

Reglas de M9 (#168):

* existen exactamente los 6 perfiles (orchestrator, reviewer, programmer,
  planner, verifier, worker) con los campos obligatorios;
* orchestrator y reviewer son de solo lectura (``write_scope`` vacío);
* ningún implementador (``write_scope`` no vacío) puede publicar ni mergear;
* los perfiles de solo lectura no cargan skills ``role-*`` de implementación;
* ``allowed_skills`` y ``handoffs`` apuntan a ids/roles reales;
* ``.cursor/agents/mr-*.md`` coincide byte a byte con lo generado.

Uso: python3 tools/validate/agents.py [--root DIR]
Exit 0 si cumple; 1 si hay errores.
"""

from __future__ import annotations

import argparse
import importlib.util
import sys
from pathlib import Path
from typing import Any

try:
    import yaml
except ImportError:  # pragma: no cover - tools project always ships PyYAML
    print("ERROR: PyYAML no instalado. uv sync --frozen", file=sys.stderr)
    sys.exit(1)

ROOT = Path(__file__).resolve().parents[2]
REGISTRY_DIRNAME = "agents"
ROLES = ("orchestrator", "reviewer", "programmer", "planner", "verifier", "worker")
REQUIRED_FIELDS = (
    "name",
    "role",
    "description",
    "read_scope",
    "write_scope",
    "allowed_skills",
    "handoffs",
    "forbidden",
)
GENERATION_FIELDS = ("intro", "instructions")
LIST_FIELDS = ("read_scope", "write_scope", "allowed_skills", "handoffs", "forbidden")
READ_ONLY_ROLES = ("orchestrator", "reviewer", "planner", "verifier")
IMPLEMENTER_ROLES = ("programmer", "worker")
RESTRICTED_CAPABILITIES = ("publish", "merge")
MAX_DESCRIPTION_CHARS = 1024
ERRORS: list[str] = []


def _generator(root: Path) -> Any:
    spec = importlib.util.spec_from_file_location("mr_agents_generate", ROOT / "tools" / "agents" / "generate.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("no se puede cargar tools/agents/generate.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def catalog_ids(root: Path) -> frozenset[str]:
    skills = root / "skills"
    if not skills.is_dir():
        return frozenset()
    return frozenset(path.name for path in skills.iterdir() if path.is_dir() and (path / "SKILL.md").is_file())


def _check_list(profile: dict[str, Any], field: str, source: str, *, allow_empty: bool) -> None:
    value = profile.get(field)
    if not isinstance(value, list) or not all(isinstance(item, str) and item.strip() for item in value):
        ERRORS.append(f"{source}: {field} debe ser una lista de cadenas no vacías")
        return
    if not value and not allow_empty:
        ERRORS.append(f"{source}: {field} no puede estar vacío")


def _validate_profile(profile: dict[str, Any], source: str, root: Path) -> None:
    missing = [field for field in (*REQUIRED_FIELDS, *GENERATION_FIELDS) if field not in profile]
    for field in missing:
        ERRORS.append(f"{source}: falta el campo obligatorio {field}")
    if missing:
        return
    name = profile["name"]
    role = profile["role"]
    if role not in ROLES:
        ERRORS.append(f"{source}: role inválido {role!r}; esperado uno de {', '.join(ROLES)}")
        return
    if name != role:
        ERRORS.append(f"{source}: name {name!r} debe coincidir con role {role!r}")
    if Path(source).stem != name:
        ERRORS.append(f"{source}: el fichero debe llamarse {name}.yaml")
    if not isinstance(profile["description"], str) or not profile["description"].strip():
        ERRORS.append(f"{source}: description vacía")
    elif len(profile["description"]) > MAX_DESCRIPTION_CHARS:
        ERRORS.append(f"{source}: description supera {MAX_DESCRIPTION_CHARS} caracteres")
    if profile.get("model") not in (None, "inherit"):
        ERRORS.append(f"{source}: model debe ser 'inherit'")
    _check_list(profile, "read_scope", source, allow_empty=False)
    _check_list(profile, "write_scope", source, allow_empty=True)
    _check_list(profile, "allowed_skills", source, allow_empty=False)
    _check_list(profile, "handoffs", source, allow_empty=True)
    _check_list(profile, "forbidden", source, allow_empty=False)
    if not all(isinstance(profile.get(field), list) for field in LIST_FIELDS):
        return
    if not isinstance(profile["instructions"], list) or not profile["instructions"]:
        ERRORS.append(f"{source}: instructions no puede estar vacío")
    elif not all(isinstance(item, str) and item.strip() for item in profile["instructions"]):
        ERRORS.append(f"{source}: cada instruction debe ser una cadena no vacía")
    if not isinstance(profile["intro"], str) or not profile["intro"].strip():
        ERRORS.append(f"{source}: intro no puede estar vacío")

    known_skills = catalog_ids(root)
    for skill in profile["allowed_skills"]:
        if skill not in known_skills:
            ERRORS.append(f"{source}: allowed_skills referencia una skill inexistente: {skill}")
    role_skills = [skill for skill in profile["allowed_skills"] if skill.startswith("role-")]
    if role in READ_ONLY_ROLES and role_skills:
        ERRORS.append(f"{source}: {role} es de solo lectura y no puede cargar skills role-*: {', '.join(role_skills)}")
    for target in profile["handoffs"]:
        if target not in ROLES:
            ERRORS.append(f"{source}: handoff a rol inexistente: {target}")
        if target == role:
            ERRORS.append(f"{source}: un perfil no puede delegarse a sí mismo ({role})")
    for capability in RESTRICTED_CAPABILITIES:
        if capability not in profile["forbidden"] and profile["write_scope"]:
            ERRORS.append(f"{source}: implementador con write_scope no vacío debe prohibir {capability}")
    if role in READ_ONLY_ROLES and profile["write_scope"]:
        ERRORS.append(f"{source}: {role} debe tener write_scope vacío")
    if role in IMPLEMENTER_ROLES and not profile["write_scope"]:
        ERRORS.append(f"{source}: {role} debe declarar un write_scope acotado")
    if role == "orchestrator":
        if "worker" not in profile["handoffs"]:
            ERRORS.append(f"{source}: orchestrator debe delegar en worker")
        if "implement" not in profile["forbidden"]:
            ERRORS.append(f"{source}: orchestrator nunca implementa; forbidden debe incluir implement")
    if role == "reviewer" and "implement" not in profile["forbidden"]:
        ERRORS.append(f"{source}: reviewer nunca implementa; forbidden debe incluir implement")
    if role == "programmer" and not role_skills:
        ERRORS.append(f"{source}: programmer debe declarar al menos una skill role-*")
    if role == "programmer" and "**/*" in profile["write_scope"]:
        ERRORS.append(f"{source}: programmer implementa un único paquete; write_scope debe acotarse")


def _check_generated(root: Path, profiles: list[dict[str, Any]], generator: Any) -> None:
    expected = generator.expected_outputs(root)
    for path, content in expected.items():
        if not path.is_file():
            ERRORS.append(f"falta el agente generado {path.relative_to(root)}; ejecuta tools/agents/generate.py")
        elif path.read_text(encoding="utf-8") != content:
            ERRORS.append(f"agente generado con deriva {path.relative_to(root)}; ejecuta tools/agents/generate.py")
    output_dir = root / generator.OUTPUT_DIRNAME
    if output_dir.is_dir():
        expected_names = {path.name for path in expected}
        for path in sorted(output_dir.glob(f"{generator.AGENT_PREFIX}-*.md")):
            if path.name not in expected_names:
                ERRORS.append(f"agente generado huérfano {path.relative_to(root)}; no existe en agents/")


def run(root: Path) -> int:
    """Valida registro y salida generada. Devuelve 0 o 1."""
    ERRORS.clear()
    registry = root / REGISTRY_DIRNAME
    if not registry.is_dir():
        ERRORS.append(f"falta el registro de perfiles {REGISTRY_DIRNAME}/")
        return 1
    paths = sorted(registry.glob("*.yaml"))
    if not paths:
        ERRORS.append(f"{REGISTRY_DIRNAME}/ no contiene perfiles *.yaml")
        return 1
    profiles: list[dict[str, Any]] = []
    for path in paths:
        try:
            data = yaml.safe_load(path.read_text(encoding="utf-8"))
        except yaml.YAMLError as exc:
            ERRORS.append(f"{path.name}: YAML inválido: {exc}")
            continue
        if not isinstance(data, dict):
            ERRORS.append(f"{path.name}: el perfil debe ser un mapa YAML")
            continue
        profiles.append(data)
        _validate_profile(data, path.name, root)
    found_roles = sorted(str(profile.get("role")) for profile in profiles)
    if found_roles != sorted(ROLES):
        ERRORS.append(f"perfiles incompletos o duplicados: {found_roles}; esperado {sorted(ROLES)}")
    if profiles and not ERRORS:
        _check_generated(root, profiles, _generator(root))
    for error in ERRORS:
        print(f"ERROR: {error}", file=sys.stderr)
    return 1 if ERRORS else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Valida agents/ y .cursor/agents/")
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args(argv)
    code = run(args.root)
    if code == 0:
        print("agents: 6 perfiles válidos y agentes generados al día")
    return code


if __name__ == "__main__":
    sys.exit(main())
