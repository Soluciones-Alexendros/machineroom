# Plan: Readiness Engine F3.3 — Afiladocs pilot

**Status:** F3.3 implementation  
**Branch:** `plan/readiness-f3-afiladocs`  
**Depends on:** F2 adapters (`plan/readiness-f2`), F3.1 machineroom pilot

## Objective

Ship one real Afiladocs offline pilot report: `audit` / `readiness --offline` against a local checkout of `Soluciones-Alexendros/afiladocs`, contrast with the `pnpm` / `make validate` facade, versioned redacted JSON under `docs/readiness/pilots/afiladocs/`. No Playwright adapter activation, no VMs, no inventing PASS from missing artifacts.

## Tasks

| ID    | Work                                                     | Done when                                                                |
| ----- | -------------------------------------------------------- | ------------------------------------------------------------------------ |
| F3.3a | Clone Afiladocs + offline audit/readiness                | Redacted `inventory.json` / `evidence.json` / `readiness.json` in pilots |
| F3.3b | Contrast vs `make validate` / Vitest / Playwright facade | `contrast.md` with UNKNOWN when no junit/sarif in adapter paths          |
| F3.3c | Pilot README + plan                                      | SHA, scores, inactive adapters (incl. `playwright`) documented           |

## Snapshot (this PR)

| Field             | Value                                      |
| ----------------- | ------------------------------------------ |
| Audited SHA       | `20d35eafe9ef003f84aa5f4094f2734b273823ed` |
| Scores (R/E/D)    | 13.33 / 13.33 / 15.0                       |
| Blocking failures | 3 (all UNKNOWN)                            |
| Pending           | 4                                          |

## Out of this PR

| ID    | Work                                             | Status          |
| ----- | ------------------------------------------------ | --------------- |
| F3.4  | Cross-pilot synthesis                            | deferred        |
| F3.3+ | Vitest→JUnit / Playwright adapter / RLS criteria | pending_adapter |
| F4+   | `roadmap.md` / reusable workflow blocking        | deferred        |

## Non-goals

- Activating inactive adapters (`playwright`, `nextest`, `linux-arch`, `debian`, …)
- QEMU / chroot / Debian install proofs
- Declaring PASS because Vitest or Playwright “would be green”
- Mutating `tools/` or Ilutex pilot paths
