"""Fixture-driven tests for DAG order, priority, and cycle detection."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, cast

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.planning.dag import (  # noqa: E402
    PlanningError,
    PlanNode,
    plan_order,
    priority_index,
)

FIXTURES = Path(__file__).parent / "fixtures" / "planning_dag.json"


def _load() -> dict[str, Any]:
    data = json.loads(FIXTURES.read_text(encoding="utf-8"))
    return cast(dict[str, Any], data)


def _nodes(raw_nodes: list[dict[str, Any]]) -> list[PlanNode]:
    return [
        PlanNode(
            node_id=str(n["node_id"]),
            severity=str(n["severity"]),
            impact=int(n.get("impact", 1)),
            exposure=int(n.get("exposure", 1)),
            effort=int(n.get("effort", 1)),
            depends_on=tuple(str(x) for x in (n.get("depends_on") or [])),
        )
        for n in raw_nodes
    ]


@pytest.mark.parametrize(
    "case_name",
    ["linear", "priority_within_ready", "tie_break_by_id", "dep_outranks_severity"],
)
def test_plan_order_cases(case_name: str) -> None:
    case = _load()[case_name]
    ordered = plan_order(_nodes(case["nodes"]))
    assert ordered == case["expected_order"]


def test_cycle_raises_planning_error() -> None:
    case = _load()["cycle"]
    with pytest.raises(PlanningError, match="cycle"):
        plan_order(_nodes(case["nodes"]))


def test_unknown_dependency_raises() -> None:
    nodes = [
        PlanNode(node_id="a", severity="R1", depends_on=("missing",)),
    ]
    with pytest.raises(PlanningError, match="unknown dependency"):
        plan_order(nodes)


def test_duplicate_node_id_raises() -> None:
    nodes = [
        PlanNode(node_id="a", severity="R1"),
        PlanNode(node_id="a", severity="R2"),
    ]
    with pytest.raises(PlanningError, match="duplicate"):
        plan_order(nodes)


def test_priority_index_from_fixture() -> None:
    for case in _load()["index_cases"]:
        node = PlanNode(
            node_id=case["node_id"],
            severity=case["severity"],
            impact=case["impact"],
            exposure=case["exposure"],
            effort=case["effort"],
        )
        assert priority_index(node) == case["expected_index"]


def test_invalid_severity_rejected() -> None:
    with pytest.raises(PlanningError, match="severity"):
        PlanNode(node_id="x", severity="R9")


def test_plan_order_stable_across_input_shuffles() -> None:
    case = _load()["priority_within_ready"]
    expected = case["expected_order"]
    nodes = _nodes(case["nodes"])
    assert plan_order(reversed(nodes)) == expected
    assert plan_order(sorted(nodes, key=lambda n: n.node_id, reverse=True)) == expected
