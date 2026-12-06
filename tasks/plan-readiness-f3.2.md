# Plan: Readiness Engine F3.2 — Ilutex pilot (offline)

**Status:** F3.2 implementation  
**Branch:** `plan/readiness-f3-ilutex`  
**Depends on:** F3.1 (`plan/readiness-f3`, PR #109)

## Objective

Ship one real Ilutex offline pilot report: `audit` / `readiness` against the local Ilutex checkout, contrast with `make validate`, versioned redacted JSON under `docs/readiness/pilots/ilutex/`. No QEMU, chroot, nextest/linux-arch activation, no Debian claim, no Afiladocs.

## Tasks

| ID    | Work                                      | Done when                                                                |
| ----- | ----------------------------------------- | ------------------------------------------------------------------------ |
| F3.2a | Offline audit/readiness on Ilutex tree    | Redacted `inventory.json` / `evidence.json` / `readiness.json` in pilots |
| F3.2b | Contrast vs `make validate`               | `contrast.md` with classification per gap                                |
| F3.2c | Pilot README + plan                       | SHA, scores, UNKNOWN inactive adapters documented                        |

## Out of this PR

| ID   | Work                              | Status   |
| ---- | --------------------------------- | -------- |
| F3.3 | Afiladocs (Vitest/Playwright/RLS) | deferred |
| F3.4 | Cross-pilot synthesis             | deferred |

## Non-goals

- Activating inactive adapters (`nextest`, `linux-arch`, `debian`, Scorecard, Trivy, …)
- Writing `roadmap.md` (F4) or reusable workflow callers / `ci-gate` blocking (F5)
- Declaring Debian/Ubuntu support despite README `.deb` docs
- Vendoring the Ilutex source tree into this monorepo
