# Plan: Readiness Engine F4 — corrective planning

**Status:** F4.1–F4.5 implementation  
**Branch:** `plan/readiness-f4-roadmap` (F4.3–F4.5); F4.1–F4.2 landed via `plan/readiness-f4-findings` (#111)  
**Depends on:** F1 contracts (`make_finding` / `finding.schema.json`), F3 pilots, F4.1–F4.2 findings/DAG

## Objective

Ship findings deduplication, DAG planner, dry-run report/roadmap CLI, schema-only DoD/agentic consumers (no verdict mutation), and a fixture detect→plan→revalidate cycle. Never create GitHub issues.

## Tasks

| ID   | Work                                                         | Done when                                                                |
| ---- | ------------------------------------------------------------ | ------------------------------------------------------------------------ |
| F4.1 | `tools/readiness/findings/` dedup + link + fingerprint reuse | merges same cause/location; distinct CVE aliases stay apart; schema OK   |
| F4.2 | `tools/readiness/planning/dag.py`                            | fixture tests: topo order, priority, deps outrank severity, cycles ERROR |
| F4.3 | Consumers `project-definition-of-done` / `plan-agentic-loop` | schema validate findings; refuse evaluation status mutation              |
| F4.4 | `report.md` / `roadmap.md` / JSON + CLI `roadmap --dry-run`  | proposals always `dry_run` + `github_issue=null`; `--out` outside repo   |
| F4.5 | Fixture cycle detect → plan → revalidate → close             | PASS revalidation closes fingerprints; partial leaves open               |

## Modules

- `tools/readiness/findings/dedup.py`
- `tools/readiness/planning/dag.py`
- `tools/readiness/reporting/{extract,report,roadmap,proposals,consumers,cycle}.py`
- `config/readiness/schemas/issue_proposal.schema.json`
- CLI: `python -m readiness.cli roadmap --dry-run --evidence <dir> [--out <dir>]`

## Non-goals

- Creating or updating GitHub issues
- Activating `ci-gate` blocking for readiness
- Writing under `docs/readiness/pilots/**` or fleet packs
