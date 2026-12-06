# Plan: Readiness Engine F3.4 — Cross-pilot synthesis

**Status:** F3.4 implementation  
**Branch:** `plan/readiness-f3-synthesis`  
**Depends on:** F3.1 (#109), F3.2 (#110), F3.3 (#112)

## Objective

Produce one cross-pilot synthesis from the three offline packs already on `main`: classify gaps as `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable`, list mandatory criteria as PASS or explicitly pending, and never invent PASS. No new audits, no `tools/` changes, no `ci-gate` blocking.

## Tasks

| ID    | Work                                         | Done when                                                                                          |
| ----- | -------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| F3.4a | Cross-table Machineroom / Ilutex / Afiladocs | [`docs/readiness/pilots/SYNTHESIS.md`](../docs/readiness/pilots/SYNTHESIS.md) with classifications |
| F3.4b | Mandatory criteria disposition               | Every scored criterion PASS or pending explicit; FP/FN section                                     |
| F3.4c | Roadmap hygiene                              | Tick F3.1–F3.3 (and F3.4) in `04-roadmap.md` when evidence is merged                               |

## Snapshot (from pilots on main)

| Pilot       | Audited SHA | Scores R/E/D         | Blocking (UNKNOWN) | Decided PASS             |
| ----------- | ----------- | -------------------- | ------------------ | ------------------------ |
| Machineroom | `852d3a3…`  | 34.78 / 34.78 / 23.0 | 3                  | structure, junit, skills |
| Ilutex      | `59b3d375…` | 10.0 / 10.0 / 20.0   | 4                  | structure                |
| Afiladocs   | `20d35eaf…` | 13.33 / 13.33 / 15.0 | 3                  | structure                |

## Out of this PR

| ID    | Work                                             | Status          |
| ----- | ------------------------------------------------ | --------------- |
| F3.2+ | QEMU / chroot / nextest / linux-arch activation  | pending_adapter |
| F3.3+ | Vitest→JUnit / Playwright adapter / RLS criteria | pending_adapter |
| F4+   | Findings DAG consumers, `roadmap` CLI dry-run    | separate tracks |
| F5/F6 | Reusable workflow, release gate, human GO        | deferred        |

## Non-goals

- Re-running `audit` / inventing new PASS or FAIL
- Mutating `tools/`, `AGENTS.md`, or individual pilot JSON packs
- Ranking products by absolute R/E/D
- Declaring DoD closed without operator GO
