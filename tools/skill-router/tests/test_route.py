"""Integration tests for deterministic skill routing."""

import importlib.util
import io
import json
import math
import sys
from collections import Counter
from pathlib import Path

import pytest

ROUTE = Path(__file__).resolve().parents[1] / "route.py"
# mutmut 3.4.0 names mutants from the source path (hyphen included).
MUTMUT_MODULE = "tools.skill-router.route"


def load():
    spec = importlib.util.spec_from_file_location(MUTMUT_MODULE, ROUTE)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules[MUTMUT_MODULE] = mod
    spec.loader.exec_module(mod)
    return mod


@pytest.mark.parametrize(
    ("prompt", "expected"),
    [
        ("audita la salud del sistema", "local-maintenance"),
        ("configura husky y pre-commit", "project-status"),
        ("define la cobertura de tests con TDD", "plan-testing"),
        ("implementa una API backend con background jobs", "role-back"),
        ("implementa una ruta cliente con un formulario frontend", "role-front"),
        ("empaqueta la app en un paquete deb", "role-linux"),
        ("hay inyección sql en esta consulta", "web-owasp"),
        ("mejora el INP de la home", "web-performance"),
        ("revisa la configuración de sshd", "local-security"),
        ("dibuja el mapa de módulos y detecta acoplamiento", "project-architecture"),
        ("¿está terminado el proyecto según el DoD?", "project-definition-of-done"),
    ],
)
def test_prompt_routes_to_expected_skill(prompt, expected):
    router = load()
    ranked = router.route(prompt, top=1)
    assert ranked[0][1]["name"] == expected
    assert ranked[0][0] > 0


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
        ranked = router.route(text)
        assert [skill["name"] for _, skill in ranked] == expected
        for score, _skill in ranked:
            assert score == 1.0


def test_tokenize_alnum_and_accents():
    router = load()
    assert router.tokenize("Hola Mundo 42") == ["hola", "mundo", "42"]
    assert router.tokenize("ÁÉÍÓÚÑ") == ["áéíóúñ"]


def test_tfidf_score_accumulates_and_normalizes():
    router = load()
    query = ["foo", "bar"]
    doc = ["foo", "bar", "baz"]
    qcounter = Counter(query)
    expected = 0.0
    doc_counter = Counter(doc)
    for token, qf in qcounter.items():
        if token in doc_counter:
            expected += doc_counter[token] * (1.0 + math.log(1.0 + qf)) * 1.5
    expected = expected / (math.sqrt(len(doc)) + 1)
    assert router.tfidf_score(query, doc, qcounter) == expected


def test_tfidf_score_zero_when_no_overlap():
    router = load()
    assert router.tfidf_score(["foo"], ["bar"], Counter(["foo"])) == 0.0


def test_default_top_is_three():
    router = load()
    prompt = "linux frontend backend plan web"
    wide = router.route(prompt, top=10)
    assert len(wide) > 3
    default = router.route(prompt)
    assert len(default) == 3
    assert [sk["name"] for _, sk in default] == [sk["name"] for _, sk in wide[:3]]


def test_trigger_matches_whole_phrases_only():
    router = load()
    assert router.contains_phrase("hay inyeccion sql esta consulta", router.phrase("inyección SQL"))
    assert not router.contains_phrase("esta consulta", router.phrase("estado"))
    assert router.phrase("Qué falta para la Release") == "falta release"


def _cli(monkeypatch, capsys, argv, stdin=""):
    monkeypatch.setattr(sys, "argv", ["route.py", *argv])
    monkeypatch.setattr(sys, "stdin", io.StringIO(stdin))
    load().main()
    return capsys.readouterr().out


def test_cli_outputs(monkeypatch, capsys):
    prompt = "audita la salud del sistema"
    rows = json.loads(_cli(monkeypatch, capsys, ["--json", "--top", "1", prompt]))
    assert [row["name"] for row in rows] == ["local-maintenance"]
    assert rows[0]["score_kind"] == "lexical_not_probabilistic"
    assert " local-maintenance -> skills/local-maintenance/SKILL.md" in _cli(monkeypatch, capsys, [], prompt)
    assert _cli(monkeypatch, capsys, ["zzzz"]).startswith("ABSTAIN")
    assert json.loads(_cli(monkeypatch, capsys, ["--json", "zzzz"]))["abstain"] is True


def test_interactive_answers_every_prompt(monkeypatch, capsys):
    stdin = "\nzzzz\naudita la salud del sistema\nexit\nzzzz\n"
    out = _cli(monkeypatch, capsys, ["--interactive"], stdin)
    assert out.count("ABSTAIN") == 1
    assert "local-maintenance" in out
    assert _cli(monkeypatch, capsys, ["--interactive"], "") == "prompt> "
