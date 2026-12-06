"""DAG planner for corrective readiness work.

Rules (spec section 4):
- Priorities R0-R3 (R0 first).
- Dependencies always precede dependents, even with lower severity.
- Within ready set: severity, then impact x exposure / effort (desc), then stable id.
- Cycles are a planning ERROR (never silently ignored).
"""

from __future__ import annotations

from collections import defaultdict, deque
from collections.abc import Iterable
from dataclasses import dataclass, field

SEVERITY_RANK = {"R0": 0, "R1": 1, "R2": 2, "R3": 3}


class PlanningError(ValueError):
    """Invalid plan graph (cycle, unknown dependency, bad fields)."""


@dataclass(frozen=True)
class PlanNode:
    node_id: str
    severity: str
    impact: int = 1
    exposure: int = 1
    effort: int = 1
    depends_on: tuple[str, ...] = field(default_factory=tuple)
    finding_id: str | None = None

    def __post_init__(self) -> None:
        if self.severity not in SEVERITY_RANK:
            raise PlanningError(f"invalid severity: {self.severity}")
        for name, value in (
            ("impact", self.impact),
            ("exposure", self.exposure),
            ("effort", self.effort),
        ):
            if not isinstance(value, int) or value < 1 or value > 5:
                raise PlanningError(f"{name} must be int 1..5, got {value!r}")


def priority_index(node: PlanNode) -> float:
    """Proposed index: impact * exposure / effort (higher = sooner)."""
    return (node.impact * node.exposure) / float(node.effort)


def _ready_sort_key(node: PlanNode) -> tuple[int, float, str]:
    # Lower tuple sorts first: lower severity rank, higher index (negated), id.
    return (SEVERITY_RANK[node.severity], -priority_index(node), node.node_id)


def plan_order(nodes: Iterable[PlanNode]) -> list[str]:
    """Return stable topological order or raise PlanningError on cycles."""
    node_list = list(nodes)
    by_id: dict[str, PlanNode] = {}
    for node in node_list:
        if node.node_id in by_id:
            raise PlanningError(f"duplicate node_id: {node.node_id}")
        by_id[node.node_id] = node

    dependents: dict[str, list[str]] = defaultdict(list)
    indegree: dict[str, int] = {nid: 0 for nid in by_id}

    for node in node_list:
        for dep in node.depends_on:
            if dep not in by_id:
                raise PlanningError(f"unknown dependency {dep!r} for {node.node_id}")
            dependents[dep].append(node.node_id)
            indegree[node.node_id] += 1

    ready = [nid for nid, deg in indegree.items() if deg == 0]
    ready.sort(key=lambda nid: _ready_sort_key(by_id[nid]))
    queue: deque[str] = deque(ready)

    ordered: list[str] = []
    while queue:
        current = queue.popleft()
        ordered.append(current)
        newly_ready: list[str] = []
        for child in sorted(dependents[current]):  # stable among peers before re-sort
            indegree[child] -= 1
            if indegree[child] == 0:
                newly_ready.append(child)
        if newly_ready:
            newly_ready.sort(key=lambda nid: _ready_sort_key(by_id[nid]))
            # Merge newly ready into remaining queue preserving global sort.
            remaining = list(queue) + newly_ready
            remaining.sort(key=lambda nid: _ready_sort_key(by_id[nid]))
            queue = deque(remaining)

    if len(ordered) != len(by_id):
        cyclic = sorted(nid for nid, deg in indegree.items() if deg > 0)
        raise PlanningError(f"cycle detected among nodes: {', '.join(cyclic)}")

    return ordered
