# Plan: Readiness Engine F4 — corrective planning (Wave 1 Track C)

**Status:** F4.1–F4.2 implementation  
**Branch:** `plan/readiness-f4-findings`  
**Depends on:** F1 contracts (`make_finding` / `finding.schema.json`), F3 pilots in flight

## Objective

Ship findings deduplication with fingerprint reuse and a deterministic DAG planner (stable order, cycle detection, priority). No roadmap CLI yet (F4.3–F4.5 → Track E).

## Tasks

| ID   | Work                                                         | Done when                                                                |
| ---- | ------------------------------------------------------------ | ------------------------------------------------------------------------ |
| F4.1 | `tools/readiness/findings/` dedup + link + fingerprint reuse | merges same cause/location; distinct CVE aliases stay apart; schema OK   |
| F4.2 | `tools/readiness/planning/dag.py`                            | fixture tests: topo order, priority, deps outrank severity, cycles ERROR |

## Modules

- `tools/readiness/findings/dedup.py` — `normalize_location`, `ensure_fingerprint`, `link_finding`, `deduplicate_findings` (reuses `fingerprint` / `make_finding`)
- `tools/readiness/planning/dag.py` — `PlanNode`, `plan_order`, `priority_index`, `PlanningError`

## Non-goals

- F4.3 DoD / agentic-loop consumers
- F4.4 `report.md` / `roadmap.md` / issue proposals / CLI `roadmap`
- F4.5 full detect→plan→revalidate fixture cycle
- Writing under `docs/readiness/pilots/**`
