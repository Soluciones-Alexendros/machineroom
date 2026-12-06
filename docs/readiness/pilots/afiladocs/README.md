# Pilot F3.3 — Afiladocs (offline)

Offline readiness audit of Soluciones-Alexendros/afiladocs from the Machineroom F2 CLI. Not a release GO. No QEMU, chroot, or inactive-adapter activation (`playwright` stays OFF).

## Snapshot

| Field                      | Value                                                                                 |
| -------------------------- | ------------------------------------------------------------------------------------- |
| Audited commit             | `20d35eafe9ef003f84aa5f4094f2734b273823ed`                                            |
| Product tree               | local checkout of `Soluciones-Alexendros/afiladocs` (not vendored into this monorepo) |
| Maturity                   | P1                                                                                    |
| Policy digest              | `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b`             |
| Scores (R / E / D)         | 13.33 / 13.33 / 15.0                                                                  |
| Blocking failures          | 3 (all UNKNOWN — no FAIL from activated adapters)                                     |
| Pending criteria           | 4                                                                                     |
| Draft profiles (discovery) | `common`, `node`, `web`                                                               |
| Draft YAML (F0.3)          | [`../../baseline/drafts/afiladocs.yaml`](../../baseline/drafts/afiladocs.yaml)        |

Draft profiles remain **inference**, not a maintainer contract (same rule as F0.3 / F3.1 / F3.2).

## Activated adapter outcomes

| Adapter   | Criterion           | Status  | Evidence                                                                |
| --------- | ------------------- | ------- | ----------------------------------------------------------------------- |
| structure | REPO-STRUCT-001     | PASS    | README + `.github/workflows`                                            |
| junit     | TEST-UNIT-001       | UNKNOWN | no `junit.xml` / `test-results/junit.xml` / `reports/junit.xml` in tree |
| skills    | SKILL-FORMAT-001    | UNKNOWN | no `skills/*/SKILL.md` catalog under Afiladocs root                     |
| sarif     | SEC-PRACTICE-001    | UNKNOWN | artifact absent (no local SARIF; semgrep not required for this pilot)   |
| cyclonedx | (inventory/license) | UNKNOWN | artifact absent (`syft` not installed; no `bom.json`)                   |

## Inactive adapters (UNKNOWN by design)

`scorecard`, `trivy`, `osv`, `nextest`, `playwright`, `maven`, `mcp`, `linkml`, `linux-arch`, `debian` — binary/VM absent; never PASS by absence. Vitest / Playwright product suites are documented in [`contrast.md`](contrast.md); they do **not** activate the `playwright` adapter in F3.3.

## Vitest / Playwright / coverage (document only)

Product facade: `pnpm test` (Vitest), `pnpm run test:coverage` (cobertura/json/html), `pnpm run test:e2e` (Playwright html/list reporters), `make validate` / `pnpm run validate`. None of these emit JUnit or SARIF into F2 adapter paths in this checkout → criteria stay **UNKNOWN**. Absence is never PASS.

## PRODUCCION-P0 / RLS (roadmap debt)

[`PRODUCCION-P0.md`](https://github.com/Soluciones-Alexendros/afiladocs/blob/main/PRODUCCION-P0.md) is an incident/recovery runbook, not a scored readiness criterion yet. Converting it (and RLS/migration fixtures) into concrete criteria remains `pending_adapter` / product backlog per [`04-roadmap.md`](../../04-roadmap.md) F3.3 text — does **not** block the offline pilot pack.

## Artifacts in this directory

- [`inventory.json`](inventory.json) — discovery plan (paths redacted)
- [`evidence.json`](evidence.json) — adapter results (redacted)
- [`readiness.json`](readiness.json) — evaluator scores
- [`contrast.md`](contrast.md) — vs `make validate` / `pnpm` facade
- [`pilot-meta.json`](pilot-meta.json) — SHA and generation notes

## Out of scope (this PR)

Cross-pilot synthesis (F3.4), `roadmap.md` (F4), reusable workflow / `ci-gate` blocking (F5), QEMU/chroot, activating `playwright` / `linux-arch` / `nextest`, inventing PASS from skip or missing artifacts.
