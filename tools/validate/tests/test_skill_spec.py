"""Tests for tools/validate/skill_spec.py."""

import importlib.util
import json
import subprocess
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
import yaml

SPEC = Path(__file__).resolve().parents[1] / "skill_spec.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("skill_spec", SPEC)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def write_skill(root: Path, name: str, body: str, desc: str | None = None) -> None:
    skill = root / "skills" / name
    skill.mkdir(parents=True)
    description = desc or (f"{name} capability. Use when the operator asks for it. Not for other families.")
    (skill / "SKILL.md").write_text(
        f"""---
name: {name}
description: >-
  {description}
license: MIT
compatibility: cursor, pi
metadata:
  author: Soluciones-Alexendros
  version: "1.0.0"
  domain: {name.split("-", 1)[0]}
  type: atomic
  language: en
---

# {name}

{body}
""",
        encoding="utf-8",
    )


def seed_catalog(root: Path, names: list[str]) -> None:
    gen_path = Path(__file__).resolve().parents[2] / "skill-index" / "generate.py"
    spec = importlib.util.spec_from_file_location("skill_index_generate", gen_path)
    assert spec is not None and spec.loader is not None
    gen = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(gen)
    index = {
        "version": "0.0.0",
        "skills": [
            {
                "name": name,
                "description": f"{name} fixture.",
                "domain": name.split("-", 1)[0],
            }
            for name in names
        ],
    }
    (root / "skill-index.json").write_text(json.dumps(index), encoding="utf-8")
    wrapped = f"{gen.START}\n{gen.render_table(index)}{gen.END}\n"
    (root / "README.md").write_text(wrapped, encoding="utf-8")
    (root / "docs").mkdir(parents=True)
    (root / "docs" / "TAXONOMY.md").write_text(wrapped, encoding="utf-8")


def run_root(root: Path) -> list[str]:
    mod = load()
    mod.ERRORS.clear()
    mod.ROOT = root
    mod.SKILLS = root / "skills"
    sdirs = mod.skill_dirs(root)
    names = {p.name for p in sdirs}
    mod.check_catalog(root, names)
    for s in sdirs:
        mod.check_skill(root, s, names)
    return list(mod.ERRORS)


def test_semver_accepts_stable_and_prerelease() -> None:
    mod = load()
    assert mod.SEMVER_RE.fullmatch("7.0.0")
    assert mod.SEMVER_RE.fullmatch("7.0.0-alpha.1")
    assert mod.SEMVER_RE.fullmatch("6.1.0")
    assert not mod.SEMVER_RE.fullmatch("7.0.0a1")


def test_description_without_boundary(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "plan-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n\n## References\n\nZ.\n",
        desc="Does something. Use when you ask for design.",
    )
    seed_catalog(tmp_path, ["plan-demo"])
    errors = run_root(tmp_path)
    assert any("exclusion" in e for e in errors)


def test_arrow_to_missing_skill(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "plan-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n\n## References\n\nZ.\n",
        desc="Does something. Use when you ask for design. Not for security (→ web-owasp).",
    )
    seed_catalog(tmp_path, ["plan-demo"])
    errors = run_root(tmp_path)
    assert any("inexistente" in e for e in errors)


def test_host_profile_heading(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "local-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n\n## Perfil de Este Equipo\n\nhost.\n\n## References\n\nZ.\n",
    )
    seed_catalog(tmp_path, ["local-demo"])
    errors = run_root(tmp_path)
    assert any("H2 prohibido" in e for e in errors)


def test_catalog_mismatch(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "plan-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n\n## References\n\nZ.\n",
    )
    seed_catalog(tmp_path, ["plan-demo", "web-ghost"])
    for rel in ("README.md", "docs/TAXONOMY.md"):
        path = tmp_path / rel
        text = path.read_text(encoding="utf-8").replace("`plan-demo`", "`plan-demo` `web-ghost`")
        path.write_text(text, encoding="utf-8")
    errors = run_root(tmp_path)
    assert any("token inexistente" in e or "bloque distinto" in e for e in errors)


def test_smoke_required_when_scripts(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "local-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n\n## Tools\n\ncli.\n\n## References\n\nZ.\n",
    )
    scripts = tmp_path / "skills" / "local-demo" / "scripts"
    scripts.mkdir()
    (scripts / "run.py").write_text("print(1)\n", encoding="utf-8")
    seed_catalog(tmp_path, ["local-demo"])
    errors = run_root(tmp_path)
    assert any("smoke_sh.sh" in e for e in errors)


def test_local_domain_is_accepted(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "local-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n",
    )
    seed_catalog(tmp_path, ["local-demo"])
    errors = run_root(tmp_path)
    assert not any("unknown domain" in e for e in errors)


def test_legacy_system_domain_is_rejected(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "system-demo",
        "## Overview\n\nX.\n\n## When to Use\n\nY.\n",
    )
    seed_catalog(tmp_path, ["system-demo"])
    errors = run_root(tmp_path)
    assert any("unknown domain" in e for e in errors)


def test_body_arrow_to_missing_skill(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "plan-demo",
        "## Overview\n\nHandoff to → `web-ghost`.\n\n## When to Use\n\nY.\n",
    )
    seed_catalog(tmp_path, ["plan-demo"])
    errors = run_root(tmp_path)
    assert any("cuerpo apunta a skill inexistente: web-ghost" in e for e in errors)


def test_body_arrow_inside_fence_is_ignored(tmp_path: Path) -> None:
    write_skill(
        tmp_path,
        "plan-demo",
        "## Overview\n\n```\n→ web-ghost\n```\n\n## When to Use\n\nY.\n",
    )
    seed_catalog(tmp_path, ["plan-demo"])
    errors = run_root(tmp_path)
    assert not any("cuerpo apunta" in e for e in errors)


def test_skill_count_claim_must_match_catalog(tmp_path: Path) -> None:
    write_skill(tmp_path, "plan-demo", "## Overview\n\nX.\n\n## When to Use\n\nY.\n")
    seed_catalog(tmp_path, ["plan-demo"])
    readme = tmp_path / "README.md"
    readme.write_text("14 skills in 5 domains.\n" + readme.read_text(encoding="utf-8"), encoding="utf-8")
    mod = load()
    mod.ERRORS.clear()
    mod.check_skill_count_claims(tmp_path, 1)
    assert any("declara 14 skills" in e for e in mod.ERRORS)


def test_role_outside_schema_enum_is_rejected(tmp_path: Path) -> None:
    write_skill(tmp_path, "plan-demo", "## Overview\n\nX.\n\n## When to Use\n\nY.\n")
    seed_catalog(tmp_path, ["plan-demo"])
    schema = tmp_path / "tools" / "contracts" / "schemas"
    schema.mkdir(parents=True)
    (schema / "plan.schema.json").write_text(
        '{"$defs": {"roles": {"enum": ["role-back", "role-linux"]}}}', encoding="utf-8"
    )
    (tmp_path / "AGENTS.md").write_text("Roles: role-back, role-front.\n", encoding="utf-8")
    mod = load()
    mod.ERRORS.clear()
    mod.check_role_list_coherence(tmp_path, {"role-back", "role-linux"})
    assert any("role-front" in e and "fuera del enum" in e for e in mod.ERRORS)


BODY = "\n# web-demo\n\n## Overview\n\nX.\n\n## When to Use\n\nY.\n"
Edit = Callable[[dict[str, Any]], object]


def frontmatter() -> dict[str, Any]:
    return {
        "name": "web-demo",
        "description": "Revisa algo. Use when toca. Not for lo demás (→ web-demo).",
        "license": "MIT",
        "compatibility": "grok-build, claude-code, codex, opencode",
        "allowed-tools": "Read, Grep",
        "metadata": {
            "author": "A",
            "version": "1.0.0",
            "domain": "web",
            "type": "audit",
            "language": "en",
            "keywords": ["web-demo", "web"],
        },
    }


def repo(root: Path, fm: dict[str, Any], body: str = BODY) -> Path:
    skill = root / "skills" / "web-demo"
    skill.mkdir(parents=True)
    text = yaml.safe_dump(fm, allow_unicode=True, sort_keys=False)
    (skill / "SKILL.md").write_text(f"---\n{text}---\n{body}", encoding="utf-8")
    seed_catalog(root, ["web-demo"])
    schema = root / "tools" / "contracts" / "schemas" / "plan.schema.json"
    schema.parent.mkdir(parents=True)
    schema.write_text('{"$defs": {"role": {"enum": ["role-uno"]}}}', encoding="utf-8")
    (root / "skills" / "role-uno").mkdir()
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    return skill


def errors(root: Path, monkeypatch: pytest.MonkeyPatch) -> str:
    """Los errores de `web-demo` y del repo; `role-uno` solo existe para el enum."""
    module = load()
    monkeypatch.setattr(module, "ROOT", root)
    monkeypatch.setattr(module, "SKILLS", root / "skills")
    module.main()
    return "\n".join(line for line in module.ERRORS if not line.startswith("[role-uno]"))


def meta(**values: object) -> Edit:
    return lambda fm: fm["metadata"].update(values)


def test_a_valid_skill_has_no_errors(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo(tmp_path, frontmatter())
    assert errors(tmp_path, monkeypatch) == ""


@pytest.mark.parametrize(
    ("change", "expected"),
    [
        (lambda fm: fm.update(name="Web_Demo"), "name inválido: 'Web_Demo'"),
        (lambda fm: fm.update(description=["x"]), "description debe ser string"),
        (lambda fm: fm.update(description="Use when x. Not for y. " + "z" * 400), "> budget 400"),
        (lambda fm: fm.update(description="Use when x. Not for y. " + "z" * 1024), "(1-1024)"),
        (lambda fm: fm.update(description="Hace algo. Not for x."), "description without 'Use when'"),
        (lambda fm: fm.update(description="Hace algo. Not for x."), "no sigue plantilla"),
        (lambda fm: fm.update(license="GPL"), "license != MIT"),
        (lambda fm: fm.update(compatibility="codex"), "compatibility debe ser"),
        (lambda fm: fm.update(metadata="x"), "metadata debe ser un dict"),
        (lambda fm: fm["metadata"].pop("author"), "metadata sin 'author'"),
        (meta(language="es"), "metadata.language='es' expected 'en'"),
        (meta(version="1.0"), "version no semver"),
        (meta(domain="otro"), "unknown domain: otro"),
        (meta(domain=["web"]), "unknown domain: ['web']"),
        (meta(type="magia"), "unknown type: magia"),
        (meta(type=["audit"]), "unknown type: ['audit']"),
        (meta(execution="web-nada"), "metadata.execution='web-nada' no existe en registry"),
        (meta(execution="web-nada"), "metadata.execution apunta a skill inexistente: web-nada"),
        (meta(execution=["web-demo"]), "metadata.execution inválido"),
        (lambda fm: fm["metadata"].pop("keywords"), "metadata.keywords ausente"),
        (meta(keywords="web"), "debe ser array, no string"),
        (meta(keywords=3), "debe ser lista: int"),
        (meta(keywords=["web"]), "debe tener al menos 2 elementos"),
        (meta(keywords=["a", "b"]), "debe incluir el nombre del skill"),
        (lambda fm: fm.pop("allowed-tools"), "allowed-tools ausente o inválido"),
        (lambda fm: fm.update({"allowed-tools": 3}), "allowed-tools ausente o inválido"),
        (lambda fm: fm.update({"allowed-tools": " "}), "allowed-tools vacío"),
        (lambda fm: fm.update({"allowed-tools": ["Read", "Bash"]}), "audit no puede incluir Write/Bash; got ['Bash']"),
        (lambda fm: fm.update({"allowed-tools": "Read Task"}), "excede máximo para type=audit: ['Task']"),
    ],
)
def test_frontmatter_rules(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, change: Edit, expected: str) -> None:
    fm = frontmatter()
    change(fm)
    repo(tmp_path, fm)
    assert expected in errors(tmp_path, monkeypatch)


def test_execution_link_follows_the_registry(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    module = load()
    monkeypatch.setitem(module._REGISTRY_CACHE, "ids", frozenset({"web-demo"}))
    module._check_execution_link("web-demo", {"type": "atomic"}, tmp_path)
    module._check_execution_link("web-demo", {"type": "audit", "execution": "web-demo"}, tmp_path)
    module._check_execution_link("web-demo", {"type": "atomic", "execution": "web-demo"}, tmp_path)
    assert module.ERRORS == [
        "[web-demo] skill en registry requiere metadata.execution",
        "[web-demo] type audit no puede declarar metadata.execution",
    ]


@pytest.mark.parametrize("broken", [None, "raises"])
def test_unreadable_registry_is_an_error(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, broken: str | None) -> None:
    def raises() -> frozenset[str]:
        raise ValueError("roto")

    module = load()
    monkeypatch.setattr(module, "_known_tool_ids_fn", raises if broken else None)
    assert module._registry_tool_ids(tmp_path) == frozenset()
    assert "[registry] cannot load tool ids" in module.ERRORS[0]


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("sin nada", "SKILL.md no empieza con '---'"),
        ("---\nname: x\n", "frontmatter sin cierre '---'"),
        ("---\n- x\n---\n", "frontmatter no es un dict YAML válido"),
        ("---\na: [\n---\n", "frontmatter YAML inválido"),
        (None, "falta SKILL.md"),
    ],
)
def test_unusable_skill_file(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, text: str | None, expected: str) -> None:
    path = repo(tmp_path, frontmatter()) / "SKILL.md"
    if text is None:
        path.unlink()
    else:
        path.write_text(text, encoding="utf-8")
    assert f"[web-demo] {expected}" in errors(tmp_path, monkeypatch)


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("\n## Overview\n", "falta H2 'When to Use'"),
        (BODY + "\n## Usage\n", "H2 prohibido: Usage"),
        (BODY + "\nedita /etc/sudoers.d/x\n", "no puede documentar sudoers.d"),
        (BODY + "x\n" * 600, "líneas (> 500)"),
        (BODY + "x" * 24_000, "tokens (> 5000)"),
    ],
)
def test_body_rules(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, body: str, expected: str) -> None:
    repo(tmp_path, frontmatter(), body)
    assert errors(tmp_path, monkeypatch).count(expected) == 1


def test_private_patterns_match_without_being_shown(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo(tmp_path, frontmatter(), BODY + "\nmaquina-aaa\n")
    monkeypatch.setenv("MACHINEROOM_PRIVATE_PATTERNS", "MAQUINA-A{2,4},(mal\n\n")
    text = errors(tmp_path, monkeypatch)
    assert "coincide con un patrón privado configurado" in text
    assert "patrón privado configurado inválido" in text
    assert "MAQUINA" not in text
    assert "(mal" not in text


def test_layout_and_residue_rules(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    skill = repo(tmp_path, frontmatter())
    for rel in (
        "agents/x",
        "references/sub/x",
        "modes/uno/references/sub/x",
        "modes/dos/x",
        "modes/suelto",
        ".archivado-1",
        "LICENSE",
        "execution.yaml",
        "scripts/__pycache__/a.pyc",
        ".pytest_cache/x",
        "scripts/tests/smoke_sh.sh",
        "scripts/conftest.py",
    ):
        (skill / rel).parent.mkdir(parents=True, exist_ok=True)
        (skill / rel).write_text("", encoding="utf-8")
    subprocess.run(["git", "add", "-f", "."], cwd=tmp_path, check=True)
    text = errors(tmp_path, monkeypatch)
    for expected in (
        "directorio prohibido: agents/",
        "references/ contiene subdirectorio: sub/",
        "modes/uno/references/ contiene subdirectorio: sub/",
        "contiene .archivado*",
        "fichero LICENSE por skill",
        "execution.yaml bajo skills/ está prohibido",
        "residuo rastreado: skills/web-demo/scripts/__pycache__/a.pyc",
        "residuo rastreado: skills/web-demo/.pytest_cache/x",
        "smoke presente sin ejecutables fuera de tests/",
    ):
        assert expected in text
    (skill / "scripts" / "run.sh").write_text("", encoding="utf-8")
    text = errors(tmp_path, monkeypatch)
    assert "smoke presente" not in text
    assert "missing H2 'Tools'" in text


def test_a_stray_skill_is_found_even_inside_a_worktree(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    root = tmp_path / ".worktrees" / "rama"
    repo(root, frontmatter())
    for rel in ("otra/SKILL.md", "node_modules/x/SKILL.md"):
        (root / rel).parent.mkdir(parents=True)
        (root / rel).write_text("", encoding="utf-8")
    assert errors(root, monkeypatch) == "[catalog] SKILL.md fuera de skills/: otra/SKILL.md"


def test_catalog_documents(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo(tmp_path, frontmatter())
    readme = tmp_path / "README.md"
    readme.write_text("sin marcas\n", encoding="utf-8")
    (tmp_path / "docs" / "TAXONOMY.md").unlink()
    text = errors(tmp_path, monkeypatch)
    assert "[catalog] README.md sin " in text
    assert "[catalog] falta docs/TAXONOMY.md" in text
    (tmp_path / "skill-index.json").write_text("{", encoding="utf-8")
    assert "[catalog] indice no disponible" in errors(tmp_path, monkeypatch)


def test_role_schema(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo(tmp_path, frontmatter())
    schema = tmp_path / "tools" / "contracts" / "schemas" / "plan.schema.json"
    schema.write_text(json.dumps({"x": [{"enum": ["role-dos"]}]}), encoding="utf-8")
    assert "declara 'role-dos' sin skill" in errors(tmp_path, monkeypatch)
    schema.write_text("{", encoding="utf-8")
    text = errors(tmp_path, monkeypatch)
    assert "[roles] no se puede leer" in text
    assert "sin enum de roles" in text
    schema.unlink()
    assert "sin enum de roles" in errors(tmp_path, monkeypatch)


def test_catalog_budget_and_missing_skills_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo(tmp_path, frontmatter())
    module = load()
    monkeypatch.setattr(module, "ROOT", tmp_path)
    monkeypatch.setattr(module, "SKILLS", tmp_path / "skills")
    monkeypatch.setattr(module, "MAX_CATALOG_DESCRIPTION_BUDGET", 5)
    assert module.main() == 1
    assert "chars > budget 5" in module.ERRORS[-1]
    monkeypatch.setattr(module, "SKILLS", tmp_path / "nada")
    assert module.main() == 1
    assert module.skill_dirs(tmp_path / "nada") == []
