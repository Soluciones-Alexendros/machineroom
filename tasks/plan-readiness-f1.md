# Plan: Readiness Engine F1 — contracts and fail-closed

**Status:** F1 implementation  
**Branch:** `plan/readiness-f1`  
**Depends on:** F0 baseline (`docs/readiness/`, PR #103)

## Objective

Ship the evaluation library and fail-closed gates: no false PASS from empty `ci-gate` needs; versioned criteria with deterministic scoring and evidence schemas. No adapters or CLI audit (F2).

## Tasks

| ID   | Work                                           | Done when                                        |
| ---- | ---------------------------------------------- | ------------------------------------------------ |
| F1.1 | `REQUIRED_JOBS` in `ci_gate.py` + callers      | empty needs / empty required fail; tests green   |
| F1.2 | `config/readiness` + catalog + Markdown parity | `criteria-reference.md` matches generator        |
| F1.3 | `tools/readiness/evaluation`                   | golden fixtures for N/A, D=0, SHA, expiry, ERROR |
| F1.4 | `tools/readiness/evidence`                     | SARIF/JUnit/SBOM validate; secrets redacted      |
| F1.5 | ADR-0023 Proposed                              | indexed; CHANGELOG notes ci-gate break           |

## Non-goals

- Adapters, discovery runtime, `machineroom audit`, fleet gates on products
- Accepting ADR-0023 without human review
- Archiving `repo-standard`
