"""Keyword normalization parity against the shared fixture."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from skill_index_load import get_generate_module  # noqa: E402

FIXTURE = ROOT / "tools" / "skill-index" / "fixtures" / "expected_keywords.json"


@pytest.fixture(scope="module")
def generate():
    return get_generate_module()


def test_normalize_keywords_list_and_historic_string(generate) -> None:
    assert generate.normalize_keywords(["alpha", " beta ", ""]) == ["alpha", "beta"]
    assert generate.normalize_keywords("alpha, beta, gamma") == ["alpha", "beta", "gamma"]
    assert generate.normalize_keywords(None) == []


def test_index_keywords_match_shared_fixture(generate) -> None:
    expected = json.loads(FIXTURE.read_text(encoding="utf-8"))
    indexed = {skill["name"]: skill["keywords"] for skill in generate.build_index(ROOT)["skills"]}
    assert set(indexed) == set(expected)
    assert len(indexed) == 18
    for name, keywords in expected.items():
        assert indexed[name] == keywords
        assert all("[" not in word and "'" not in word for word in indexed[name])


def test_frontmatter_keywords_equal_index(generate) -> None:
    indexed = {skill["name"]: skill["keywords"] for skill in generate.build_index(ROOT)["skills"]}
    for path in sorted((ROOT / "skills").glob("*/SKILL.md")):
        frontmatter = yaml.safe_load(path.read_text(encoding="utf-8").split("---", 2)[1])
        name = path.parent.name
        assert indexed[name] == list(frontmatter.get("metadata", {}).get("keywords") or [])
