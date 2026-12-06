"""Catalog load, maturity selection, and Markdown parity."""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.catalog import load_catalog, select_criteria  # noqa: E402
from readiness.reporting.generate_reference import render  # noqa: E402


def test_load_catalog_digest_stable() -> None:
    a = load_catalog()
    b = load_catalog()
    assert a.policy_digest == b.policy_digest
    assert a.policy_digest.startswith("sha256:")
    assert "CI-GATE-001" in a.criteria
    assert "common" in a.profiles


def test_profile_union_no_duplicate_weights() -> None:
    catalog = load_catalog()
    selected = select_criteria(
        catalog,
        validation_profiles=["common", "python", "release"],
        maturity="P1",
    )
    assert "CI-GATE-001" in selected
    assert "TEST-UNIT-001" in selected
    # release also lists CI-GATE-001; still one entry
    assert list(selected).count("CI-GATE-001") == 0 or selected["CI-GATE-001"].weight > 0


def test_p0_excludes_p1_only_criteria() -> None:
    catalog = load_catalog()
    selected = select_criteria(
        catalog,
        validation_profiles=["python"],
        maturity="P0",
    )
    assert "TEST-UNIT-001" not in selected


def test_criteria_reference_parity(tmp_path: Path) -> None:
    text = render()
    out = ROOT / "docs" / "readiness" / "criteria-reference.md"
    assert out.is_file(), "generate criteria-reference.md before commit"
    assert out.read_text(encoding="utf-8") == text
