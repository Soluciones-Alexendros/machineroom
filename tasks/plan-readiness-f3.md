# Plan: Readiness Engine F3 — Machineroom pilot (F3.1)

**Status:** F3.1 implementation  
**Branch:** `plan/readiness-f3`  
**Depends on:** F2 (`plan/readiness-f2`, PR #107)

## Objective

Ship one real Machineroom pilot report: offline `audit` / `readiness` on this checkout, contrast with `run-validation.sh`, versioned redacted JSON under `docs/readiness/pilots/machineroom/`. No Ilutex/Afiladocs, no VMs, no new scanners, no `ci-gate` blocking.

## Tasks

| ID    | Work                                      | Done when                                                                |
| ----- | ----------------------------------------- | ------------------------------------------------------------------------ |
| F3.1a | Local artifacts + offline audit/readiness | Redacted `inventory.json` / `evidence.json` / `readiness.json` in pilots |
| F3.1b | Contrast vs `run-validation.sh`           | `contrast.md` with classification per gap                                |
| F3.1c | Pilot README + plan                       | SHA, scores, UNKNOWN inactive adapters documented                        |

## Out of this PR

| ID   | Work                              | Status   |
| ---- | --------------------------------- | -------- |
| F3.2 | Ilutex (Rust/PKGBUILD/VM)         | deferred |
| F3.3 | Afiladocs (Vitest/Playwright/RLS) | deferred |
| F3.4 | Cross-pilot synthesis             | deferred |

## Non-goals

- Activating inactive adapters (Scorecard, Trivy, nextest, Playwright, …)
- Writing `roadmap.md` (F4) or reusable workflow callers (F5)
- Declaring Debian/Ubuntu support
