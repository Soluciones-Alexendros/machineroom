"""Formal exceptions.yaml → N/A evidence (not PASS)."""

from __future__ import annotations

import sys
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.catalog import load_catalog  # noqa: E402
from readiness.evaluation.engine import evaluate  # noqa: E402
from readiness.exceptions_loader import load_exceptions, merge_exceptions  # noqa: E402


def test_dist_arch_na_from_exceptions_yaml(tmp_path: Path) -> None:
    exc_dir = tmp_path / "docs/readiness"
    exc_dir.mkdir(parents=True)
    (exc_dir / "exceptions.yaml").write_text(
        yaml.safe_dump(
            {
                "schema_version": 1,
                "items": [
                    {
                        "criterion_id": "DIST-ARCH-001",
                        "status": "N/A",
                        "na_rule": "test-rule",
                        "na_justification": "EXC-test",
                        "reason": "not_applicable per EXC-test",
                        "expires": "2099-01-01",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    loaded = load_exceptions(tmp_path)
    assert "DIST-ARCH-001" in loaded
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["linux-arch"],
        maturity="P1",
        expected_commit="offline",
        evidence_by_criterion=merge_exceptions({}, loaded),
    )
    assert result.by_criterion["DIST-ARCH-001"]["status"] == "N/A"
    assert result.blocking_failures == 0
