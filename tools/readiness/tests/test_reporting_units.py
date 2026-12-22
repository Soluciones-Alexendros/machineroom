"""Piezas pequeñas de readiness: referencia, extracción, consumidores, excepciones y evaluación."""

from __future__ import annotations

import json
import sys
from datetime import UTC, datetime, timedelta
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.adapters.ci_gate import CiGateAdapter, _parse_doc  # noqa: E402
from readiness.evaluation.engine import (  # noqa: E402
    CriterionEvidence,
    _parse_ts,
    aggregate_statuses,
    resolve_criterion_status,
)
from readiness.exceptions_loader import exceptions_document, load_exceptions  # noqa: E402
from readiness.reporting import generate_reference  # noqa: E402
from readiness.reporting.consumers import (  # noqa: E402
    ConsumerError,
    assert_verdicts_unchanged,
    integrate_consumer_output,
    validate_consumer_findings,
)
from readiness.reporting.extract import collect_findings, findings_from_evidence_adapters  # noqa: E402

NOW = datetime(2026, 1, 2, tzinfo=UTC)
FINDING = {"summary": "algo", "criterion_id": "X-001"}


def test_reference_write_and_check(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = tmp_path / "a" / "ref.md"
    argv = ["--out", str(out)]
    assert generate_reference.main([*argv, "--check"]) == 1
    assert generate_reference.main([*argv, "--write"]) == 0
    assert generate_reference.main([*argv, "--check"]) == 0
    out.write_text("viejo", encoding="utf-8")
    capsys.readouterr()
    assert generate_reference.main([*argv, "--check"]) == 1
    assert "stale" in capsys.readouterr().err
    assert generate_reference.main(argv) == 0
    assert capsys.readouterr().out.startswith("# Readiness criteria reference")
    assert out.read_text(encoding="utf-8") == "viejo"


def test_extract_ignores_malformed_documents() -> None:
    finding = validate_consumer_findings([FINDING], consumer_id="plan-agentic-loop")[0]
    assert findings_from_evidence_adapters({"adapters": 3}) == []
    assert findings_from_evidence_adapters({"adapters": ["x", {"findings": 3}, {"findings": ["x"]}]}) == []
    adapters = {"adapters": [{"findings": [finding]}]}
    assert findings_from_evidence_adapters(adapters) == collect_findings(evidence=adapters, explicit=[finding])
    assert collect_findings(readiness={"by_criterion": []}) == []


@pytest.mark.parametrize(
    ("change", "expected"),
    [
        ({"summary": " "}, "missing summary"),
        ({"kind": "x"}, "invalid finding kind"),
        ({"status": "x"}, "invalid finding status"),
        ({"severity": "x"}, "invalid severity"),
        ({"evidence_ids": [1]}, "evidence_ids must be strings"),
    ],
)
def test_consumer_findings_are_validated(change: dict[str, Any], expected: str) -> None:
    with pytest.raises(ConsumerError, match=expected):
        validate_consumer_findings([{**FINDING, **change}], consumer_id="plan-agentic-loop")


def test_consumers_cannot_touch_the_verdict() -> None:
    with pytest.raises(ConsumerError, match="unsupported consumer"):
        validate_consumer_findings([], consumer_id="otro")
    before = {"X": {"status": "FAIL", "weight": 1}}
    for after, expected in (
        ({}, "must not add/remove"),
        ({"X": {"status": "PASS", "weight": 1}}, "must not mutate verdict"),
        ({"X": {"status": "FAIL", "weight": 2}}, "must not mutate weight"),
    ):
        with pytest.raises(ConsumerError, match=expected):
            integrate_consumer_output(
                consumer_id="plan-agentic-loop", findings=[], evaluation_by_criterion=before, mutated_evaluation=after
            )
    assert_verdicts_unchanged(before, before)
    # La huella que trae el consumidor no manda: se recalcula del contenido.
    own = validate_consumer_findings([FINDING], consumer_id="plan-agentic-loop")
    forged = [{**FINDING, "fingerprint": "f" * 16}]
    assert validate_consumer_findings(forged, consumer_id="plan-agentic-loop") == own


def test_exceptions_that_do_not_count(tmp_path: Path) -> None:
    path = tmp_path / "docs" / "readiness" / "exceptions.yaml"
    path.parent.mkdir(parents=True)
    assert load_exceptions(tmp_path) == {}
    for content in (b"a: [", b"\xff", b"[]", b"items: 3"):
        path.write_bytes(content)
        assert load_exceptions(tmp_path) == {}
    base = {"na_rule": "r", "na_justification": "j"}
    items = [
        "x",
        base,
        {"criterion_id": "PASA", "status": "PASS", **base},
        {"criterion_id": "SIN-REGLA"},
        {"criterion_id": "CADUCADA", "expires": "2026-01-01", **base},
        {"criterion_id": "MAL-FECHA", "expires": "ayer", **base},
        {"criterion_id": "MAL-TIPO", "expires": 3, **base},
        {"criterion_id": "VALE", "expires": "2026-01-02", **base},
        {"criterion_id": "SIEMPRE", **base},
    ]
    path.write_text(json.dumps({"items": items}), encoding="utf-8")
    assert sorted(load_exceptions(tmp_path, now=NOW)) == ["SIEMPRE", "VALE"]
    assert exceptions_document(tmp_path)["present"] is True


def status(**fields: Any) -> str:
    criterion: Any = SimpleNamespace(freshness_hours=1.0)
    evidence = [CriterionEvidence(**fields)] if fields else []
    return resolve_criterion_status(criterion, evidence, expected_commit="abc", now=NOW)[0]


def test_criterion_resolution() -> None:
    old = NOW - timedelta(hours=2)
    assert status() == "UNKNOWN"
    assert status(status="PASS", commit_sha="abc", observed_at=NOW) == "PASS"
    assert status(status="PASS", commit_sha="otro") == "ERROR"
    assert status(status="PASS", expires_at=old) == "UNKNOWN"
    assert status(status="PASS", observed_at=old) == "UNKNOWN"
    assert status(status="PASS", tool_error=True) == "ERROR"
    assert status(status="VERDE") == "ERROR"
    assert status(status="N/A") == "ERROR"
    assert status(status="N/A", na_rule="r", na_justification="j") == "N/A"
    assert aggregate_statuses(["PASS", "N/A", "FAIL", "ERROR"]) == "FAIL"
    assert aggregate_statuses([]) == "UNKNOWN"


def test_timestamps() -> None:
    assert _parse_ts(None) is None
    assert _parse_ts("2026-01-02T00:00:00Z") == NOW
    assert _parse_ts(datetime(2026, 1, 2)) == NOW  # noqa: DTZ001 — el caso es la fecha sin zona
    assert _parse_ts(NOW) is NOW


@pytest.mark.parametrize(
    "document",
    [
        "{",
        "[]",
        "{}",
        '{"needs": {}}',
        '{"needs": {}, "required_jobs": 3}',
        '{"needs": {}, "required_jobs": [], "allowed_skips": 3}',
    ],
)
def test_ci_gate_malformed_evidence_is_an_error(tmp_path: Path, document: str) -> None:
    path = tmp_path / "reports" / "ci-gate.json"
    path.parent.mkdir()
    path.write_text(document, encoding="utf-8")
    assert CiGateAdapter().run(tmp_path).status == "ERROR"


def test_ci_gate_escaping_evidence_is_absent(tmp_path: Path) -> None:
    root = tmp_path / "repo"
    (root / "reports").mkdir(parents=True)
    (tmp_path / "fuera.json").write_text("{}", encoding="utf-8")
    (root / "reports" / "ci-gate.json").symlink_to(tmp_path / "fuera.json")
    assert CiGateAdapter().run(root).status == "UNKNOWN"
    assert _parse_doc({"needs": {}, "required_jobs": "a b", "allowed_skips": "b"}) == ({}, {"a", "b"}, {"b"}, False)
