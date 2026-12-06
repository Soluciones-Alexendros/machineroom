# Pilot F3.2 — Ilutex (offline)

Offline readiness audit of Soluciones-Alexendros/ilutex from the Machineroom F2 CLI. Not a release GO. No QEMU, chroot, or inactive-adapter activation.

## Snapshot

| Field                      | Value                                                                              |
| -------------------------- | ---------------------------------------------------------------------------------- |
| Audited commit             | `59b3d375785267479a696d6cd4ee1c2f301649cf`                                         |
| Product tree               | local checkout `/home/alexendros/Work/ilutex` (not vendored into this monorepo)    |
| Maturity                   | P1                                                                                 |
| Policy digest              | `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b`          |
| Scores (R / E / D)         | 10.0 / 10.0 / 20.0                                                                 |
| Blocking failures          | 4 (all UNKNOWN — no FAIL from activated adapters)                                  |
| Pending criteria           | 5                                                                                  |
| Draft profiles (discovery) | `common`, `node`, `rust`, `linux-arch`                                             |
| Draft YAML (F0.3)          | [`../../baseline/drafts/ilutex.yaml`](../../baseline/drafts/ilutex.yaml)           |

Draft profiles remain **inference**, not a maintainer contract (same rule as F0.3 / F3.1).

## Activated adapter outcomes

| Adapter   | Criterion           | Status  | Evidence                                              |
| --------- | ------------------- | ------- | ----------------------------------------------------- |
| structure | REPO-STRUCT-001     | PASS    | README + `.github/workflows`                          |
| junit     | TEST-UNIT-001       | UNKNOWN | no `junit.xml` / `reports/junit.xml`; nextest absent  |
| skills    | SKILL-FORMAT-001    | UNKNOWN | no `skills/*/SKILL.md` catalog under Ilutex root      |
| sarif     | SEC-PRACTICE-001    | UNKNOWN | artifact absent (semgrep not installed)               |
| cyclonedx | (inventory/license) | UNKNOWN | artifact absent (syft not installed)                  |

## Inactive adapters (UNKNOWN by design)

`scorecard`, `trivy`, `osv`, `nextest`, `playwright`, `maven`, `mcp`, `linkml`, `linux-arch`, `debian` — binary/VM absent; never PASS by absence. PKGBUILD/AUR/Omarchy are discovery markers only; real install deferred.

## Debian / `.deb` drift (document only)

Ilutex README documents `.deb` / Debian / Ubuntu install paths. F0 draft [`ilutex.yaml`](../../baseline/drafts/ilutex.yaml) lists `explicitly_not_declared: debian_ubuntu_support`. This pilot **does not** credit Debian/Ubuntu support; adapter `debian` stays inactive → UNKNOWN.

## Artifacts in this directory

- [`inventory.json`](inventory.json) — discovery plan (paths redacted)
- [`evidence.json`](evidence.json) — adapter results (redacted)
- [`readiness.json`](readiness.json) — evaluator scores
- [`contrast.md`](contrast.md) — vs `make validate`
- [`pilot-meta.json`](pilot-meta.json) — SHA and generation notes

## Out of scope (this PR)

Afiladocs (F3.3), cross-pilot synthesis (F3.4), `roadmap.md` (F4), reusable workflow / `ci-gate` blocking (F5), QEMU/chroot, activating `linux-arch` / `nextest`.
