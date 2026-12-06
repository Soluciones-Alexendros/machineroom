# Pilot F3.1 — Machineroom

Self-audit of Soluciones-Alexendros/machineroom with the F2 offline readiness CLI. Not a release GO.

## Snapshot

| Field                      | Value                                                                              |
| -------------------------- | ---------------------------------------------------------------------------------- |
| Audited commit             | `8cd92ba43b8ed52f07528da2993c0295a03eb704` (Wave B refresh)                        |
| Maturity                   | P1                                                                                 |
| Policy digest              | `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b`          |
| Scores (R / E / D)         | 69.57 / 69.57 / 23.0                                                               |
| Blocking failures          | 0 (`DIST-ARCH-001` formal N/A — [`exceptions.md`](exceptions.md))                    |
| Pending criteria           | 1 (`TEST-COV-001`, non-blocking)                                                   |
| Draft profiles (discovery) | `common`, `node`, `skills`, `linux-arch`, `release`                                |
| Draft YAML (F0.3)          | [`../../baseline/drafts/machineroom.yaml`](../../baseline/drafts/machineroom.yaml) |

Draft profiles remain **inference**, not a maintainer contract (same rule as F0.3).

## Activated adapter outcomes

| Adapter   | Criterion           | Status  | Evidence                                |
| --------- | ------------------- | ------- | --------------------------------------- |
| structure | REPO-STRUCT-001     | PASS    | README + `.github/workflows`            |
| ci-gate   | CI-GATE-001         | PASS    | `reports/ci-gate.json` (staging)        |
| junit     | TEST-UNIT-001       | PASS    | `reports/junit.xml` (staging)           |
| skills    | SKILL-FORMAT-001    | PASS    | 18 skill frontmatters                   |
| sarif     | SEC-PRACTICE-001    | PASS    | `reports/results.sarif` (staging)       |
| cyclonedx | (inventory/license) | UNKNOWN | artifact absent (syft not installed)    |

## Inactive adapters (UNKNOWN by design)

`scorecard`, `trivy`, `osv`, `nextest`, `playwright`, `maven`, `mcp`, `linkml`, `linux-arch`, `debian` — binary/VM absent; deferred to F3.2+ / F5.

## Artifacts in this directory

- [`inventory.json`](inventory.json) — discovery plan
- [`evidence.json`](evidence.json) — adapter results (redacted)
- [`readiness.json`](readiness.json) — evaluator scores
- [`contrast.md`](contrast.md) — vs `run-validation.sh`
- [`pilot-meta.json`](pilot-meta.json) — SHA and generation notes

## Out of scope (this PR)

Ilutex (F3.2), Afiladocs (F3.3), cross-pilot synthesis (F3.4), `roadmap.md` (F4), reusable workflow / `ci-gate` blocking (F5).
