"""Cada regla de tools/validate/agents.py sobre una copia del registro real."""

from __future__ import annotations

import shutil
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from validate import agents  # noqa: E402

Edit = Callable[[dict[str, Any]], object]


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    shutil.copytree(ROOT / "agents", tmp_path / "agents")
    shutil.copytree(ROOT / ".cursor" / "agents", tmp_path / ".cursor" / "agents")
    for skill in agents.catalog_ids(ROOT):
        (tmp_path / "skills" / skill).mkdir(parents=True)
        (tmp_path / "skills" / skill / "SKILL.md").write_text("x\n", encoding="utf-8")
    return tmp_path


def edit(repo: Path, role: str, change: Edit) -> None:
    path = repo / "agents" / f"{role}.yaml"
    profile = yaml.safe_load(path.read_text(encoding="utf-8"))
    change(profile)
    path.write_text(yaml.safe_dump(profile, allow_unicode=True), encoding="utf-8")


def test_the_real_registry_passes(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert agents.main(["--root", str(repo)]) == 0
    assert "6 perfiles válidos" in capsys.readouterr().out


@pytest.mark.parametrize(
    ("role", "change", "expected"),
    [
        ("worker", lambda p: p.pop("intro"), "falta el campo obligatorio intro"),
        ("worker", lambda p: p.update(role="boss"), "role inválido 'boss'"),
        ("worker", lambda p: p.update(name="otro"), "name 'otro' debe coincidir con role 'worker'"),
        ("worker", lambda p: p.update(name="otro"), "el fichero debe llamarse otro.yaml"),
        ("worker", lambda p: p.update(description=" "), "description vacía"),
        ("worker", lambda p: p.update(description="x" * 1025), "description supera 1024 caracteres"),
        ("worker", lambda p: p.update(model="opus"), "model debe ser 'inherit'"),
        ("worker", lambda p: p.update(read_scope=[]), "read_scope no puede estar vacío"),
        ("worker", lambda p: p.update(allowed_skills=[3]), "allowed_skills debe ser una lista de cadenas"),
        ("worker", lambda p: p.update(handoffs="planner"), "handoffs debe ser una lista de cadenas"),
        ("worker", lambda p: p.update(instructions=[]), "instructions no puede estar vacío"),
        ("worker", lambda p: p.update(instructions=[""]), "cada instruction debe ser una cadena no vacía"),
        ("worker", lambda p: p.update(intro=""), "intro no puede estar vacío"),
        ("worker", lambda p: p.update(allowed_skills=["web-no"]), "skill inexistente: web-no"),
        ("worker", lambda p: p.update(handoffs=["boss"]), "handoff a rol inexistente: boss"),
        ("worker", lambda p: p.update(handoffs=["worker"]), "no puede delegarse a sí mismo"),
        ("worker", lambda p: p["forbidden"].remove("merge"), "debe prohibir merge"),
        ("worker", lambda p: p.update(write_scope=[]), "debe declarar un write_scope acotado"),
        ("planner", lambda p: p.update(write_scope=["a"]), "planner debe tener write_scope vacío"),
        ("reviewer", lambda p: p["allowed_skills"].append("role-linux"), "no puede cargar skills role-*: role-linux"),
        ("reviewer", lambda p: p["forbidden"].remove("implement"), "reviewer nunca implementa"),
        ("orchestrator", lambda p: p["forbidden"].remove("implement"), "orchestrator nunca implementa"),
        ("orchestrator", lambda p: p["handoffs"].remove("worker"), "orchestrator debe delegar en worker"),
        ("programmer", lambda p: p.update(allowed_skills=["web-owasp"]), "al menos una skill role-*"),
        ("programmer", lambda p: p.update(write_scope=["**/*"]), "write_scope debe acotarse"),
        ("worker", lambda p: p.update(intro="Otra intro."), "agente generado con deriva"),
    ],
)
def test_each_rule_is_reported(
    repo: Path, capsys: pytest.CaptureFixture[str], role: str, change: Edit, expected: str
) -> None:
    edit(repo, role, change)
    assert agents.main(["--root", str(repo)]) == 1
    assert expected in capsys.readouterr().err


def test_generated_agents_missing_or_orphan(repo: Path) -> None:
    output = repo / ".cursor" / "agents"
    (output / "mr-worker.md").rename(output / "mr-viejo.md")
    assert agents.run(repo) == 1
    assert "falta el agente generado .cursor/agents/mr-worker.md" in agents.ERRORS[0]
    assert "agente generado huérfano .cursor/agents/mr-viejo.md" in agents.ERRORS[1]


def test_unusable_registry_says_why(repo: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (repo / "agents" / "worker.yaml").write_text("a: [\n", encoding="utf-8")
    (repo / "agents" / "planner.yaml").write_text("- a\n", encoding="utf-8")
    assert agents.run(repo) == 1
    text = capsys.readouterr().err
    assert "worker.yaml: YAML inválido" in text
    assert "planner.yaml: el perfil debe ser un mapa YAML" in text
    assert "perfiles incompletos o duplicados" in text

    for path in (repo / "agents").iterdir():
        path.unlink()
    assert agents.run(repo) == 1
    assert "no contiene perfiles" in capsys.readouterr().err
    (repo / "agents").rmdir()
    assert agents.run(repo) == 1
    assert "falta el registro de perfiles" in capsys.readouterr().err
    assert agents.catalog_ids(repo / "nada") == frozenset()
