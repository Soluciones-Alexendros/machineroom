"""Fase 6: portable metadata projection + transitional keyword reader."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from skill_index_load import get_generate_module  # noqa: E402


@pytest.fixture(scope="module")
def generate():
    return get_generate_module()


def test_transitional_reader_accepts_list_and_string(generate) -> None:
    assert generate.normalize_keywords(["a", "b"]) == ["a", "b"]
    assert generate.normalize_keywords("a, b , c") == ["a", "b", "c"]


def test_portable_projection_fields(generate) -> None:
    assert generate.project_keywords_portable(["web-owasp", "web", "owasp"]) == "web-owasp, web, owasp"
    assert generate.project_allowed_tools_portable("Read, Grep, Glob") == "Read Grep Glob"
    assert generate.project_allowed_tools_portable(["Read", "Grep"]) == "Read Grep"
    assert generate.discovery_vocab_from_triggers(["auditar", " audit ", ""]) == ["audit", "auditar"]


def test_index_includes_metadata_portable_and_intent_vocab(generate) -> None:
    skills = {s["name"]: s for s in generate.build_index(ROOT)["skills"]}
    assert len(skills) == 18
    for name, skill in skills.items():
        portable = skill["metadata_portable"]
        assert portable["keywords"] == generate.project_keywords_portable(skill["keywords"])
        assert isinstance(portable["allowed-tools"], str)
        assert isinstance(portable["discovery_vocab"], list)
        # discovery_vocab is the ES/EN router vocab projected from intent-map
        assert portable["discovery_vocab"] == sorted(skill["triggers"])
        assert set(portable["discovery_vocab"]) == set(skill["triggers"])
