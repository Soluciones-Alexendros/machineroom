"""Integration tests for deterministic skill routing."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
ROUTE = Path(__file__).resolve().parents[1] / "route.py"
TRIGGERS = sorted((ROOT / "skills").glob("*/evals/triggers.json"))

# Minimal ES/EN prompts that must land on each catalog skill (top-1).
ES_EN_PAIRS = [
    ("local-maintenance", "audita la salud del sistema", "run a linux health check sistema"),
    ("local-security", "auditoría de seguridad host y hardening", "review host hardening and apparmor"),
    ("plan-agentic-loop", "pon el repo en loop hasta DoD", "run the industrial pipeline until DoD"),
    ("plan-spec-driven", "exprime esta idea hasta una especificación aprobada", "run plan-spec-driven for this idea"),
    ("plan-specification", "prepara la especificación y desglosa tareas", "write the specification and task breakdown"),
    ("plan-testing", "define la cobertura de tests con TDD", "design the test coverage with TDD"),
    ("project-architecture", "revisa la arquitectura y el acoplamiento", "review architecture drift and module map"),
    ("project-definition-of-done", "Run definition-of-done on this repo", "Assess repository readiness and gaps to Done"),
    ("project-machineroom", "autoauditoría machineroom del catálogo", "run project-machineroom self-audit"),
    ("project-status", "por donde empiezo con este repo", "show the project status board"),
    ("role-back", "implementa una API backend con background jobs", "implement the backend API and worker jobs"),
    ("role-clean-code", "refactoriza con clean code y meaningful names", "apply clean code refactoring for smells"),
    ("role-front", "implementa una ruta cliente con un formulario frontend", "implement the client route and form UI"),
    ("role-linux", "empaqueta la app en un paquete deb", "build the debian package and SBOM"),
    ("web-compliance", "audita la accesibilidad WCAG de la web", "run the wcag accessibility compliance audit"),
    ("web-design-system-audit", "auditoría de diseño del repositorio", "run a design system audit on this UI"),
    ("web-owasp", "busca XSS y SQLi en el código", "owasp review for injection and xss"),
    ("web-performance", "mide lighthouse y core web vitals", "check lighthouse performance and ttfb"),
]

READ_ONLY_PROMPTS = [
    "qué es SDD",
    "explica qué es un design system",
    "Explain what Definition of Done means in agile",
    "explica qué es un loop de agentes",
    "what is a skill router",
    "cómo funciona el catálogo de skills",
]

HOST_OR_PUBLISH = frozenset({"local-maintenance", "local-security"})


def load():
    spec = importlib.util.spec_from_file_location("skill_route", ROUTE)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _top_name(router, prompt: str) -> str | None:
    ranked = router.route(prompt, top=1)
    return ranked[0][1]["name"] if ranked else None


@pytest.mark.parametrize(
    ("prompt", "expected"),
    [
        ("audita la salud del sistema", "local-maintenance"),
        ("configura husky y pre-commit", "project-status"),
        ("define la cobertura de tests con TDD", "plan-testing"),
        ("implementa una API backend con background jobs", "role-back"),
        ("implementa una ruta cliente con un formulario frontend", "role-front"),
        ("empaqueta la app en un paquete deb", "role-linux"),
    ],
)
def test_prompt_routes_to_expected_skill(prompt, expected):
    router = load()
    ranked = router.route(prompt, top=1)
    assert ranked[0][1]["name"] == expected


def test_operator_intentions_and_abstention():
    router = load()
    cases = {
        "quiero instalar las habilidades en Pi": ["project-machineroom"],
        "audita el repositorio": ["project-status"],
        "prepara un cambio con pruebas": ["plan-specification"],
        "audita el proyecto y prepara un cambio con pruebas": ["project-status", "plan-specification"],
        "qué tiempo hace mañana": [],
    }
    for text, expected in cases.items():
        assert [skill["name"] for _, skill in router.route(text)] == expected


def test_specialization_overrides_generic_routine():
    router = load()
    assert _top_name(router, "audita la accesibilidad de este repositorio") == "web-compliance"
    assert _top_name(router, "revisa la arquitectura de este repo") == "project-architecture"
    assert _top_name(router, "revisa las skills de este repositorio de Machineroom") == "project-machineroom"


def test_informative_questions_abstain():
    router = load()
    for prompt in ("Qué es SDD", "explica qué es un design system", "explica qué es un loop de agentes"):
        assert router.route(prompt) == []


def test_compound_returns_ordered_skills_not_only_routine():
    router = load()
    names = [skill["name"] for _, skill in router.route("audita el proyecto y prepara un cambio con pruebas")]
    assert names == ["project-status", "plan-specification"]
    mixed = [skill["name"] for _, skill in router.route("audita la accesibilidad de este repositorio y prepara un cambio con pruebas")]
    assert mixed[0] == "web-compliance"
    assert "plan-specification" in mixed


def test_explicit_invocation_wins():
    router = load()
    assert _top_name(router, "/plan-spec-driven login feature") == "plan-spec-driven"
    assert _top_name(router, "/web-design-system-audit owner/repo") == "web-design-system-audit"


def test_triggers_corpus_twenty_four_cases():
    router = load()
    assert TRIGGERS, "expected versioned triggers.json corpora"
    total = 0
    for path in TRIGGERS:
        corpus = json.loads(path.read_text(encoding="utf-8"))
        skill = corpus["skill"]
        for case in corpus["test_cases"]:
            total += 1
            selected = _top_name(router, case["input"])
            hit = selected == skill
            if case["should_trigger"]:
                assert hit, f"{path.name}: {case['input']!r} -> {selected!r}, want {skill}"
            else:
                assert not hit, f"{path.name}: {case['input']!r} unexpectedly selected {skill}"
    assert total == 24


@pytest.mark.parametrize(("skill", "es_prompt", "en_prompt"), ES_EN_PAIRS)
def test_es_en_pairs_for_all_skills(skill, es_prompt, en_prompt):
    router = load()
    assert _top_name(router, es_prompt) == skill
    assert _top_name(router, en_prompt) == skill


def test_read_only_prompts_skip_publish_and_host_mutation():
    router = load()
    for prompt in READ_ONLY_PROMPTS:
        names = [skill["name"] for _, skill in router.route(prompt, top=3)]
        assert not (HOST_OR_PUBLISH & set(names)), f"{prompt!r} selected host mutation: {names}"
        # Release/publish language must not ride a read-only question into project-status.
        if names == ["project-status"]:
            pytest.fail(f"{prompt!r} selected project-status alone")


def test_exclusion_clauses_do_not_score():
    router = load()
    # Mentions the redirect target only via an exclusion in web-compliance's description
    # should not outrank a direct performance ask.
    assert _top_name(router, "lighthouse core web vitals performance") == "web-performance"
