# Fleet status — ilutex

Offline classification for Soluciones-Alexendros/ilutex. **Not a release GO.** Absence of FAIL is not fleet PASS while blocking UNKNOWN criteria remain.

## Snapshot

| Field                      | Value                                                                     |
| -------------------------- | ------------------------------------------------------------------------- |
| Classification             | `classified_offline_unknown_debt`                                         |
| Evidence mode              | offline `audit` + `readiness` (F2 adapters)                               |
| Audited commit             | `59b3d375785267479a696d6cd4ee1c2f301649cf`                                |
| Maturity (CLI)             | `P1`                                                                      |
| Policy digest              | `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b` |
| Scores (R / E / D)         | 10.0 / 10.0 / 20.0                                                        |
| Blocking failures          | 4 (UNKNOWN counts; never treat absence as PASS)                           |
| Pending criteria           | 5                                                                         |
| Draft profiles (discovery) | `common`, `node`, `rust`, `linux-arch`                                    |
| Wave hint                  | `pilot`                                                                   |
| Draft YAML (F0.3)          | [`../../baseline/drafts/ilutex.yaml`](../../baseline/drafts/ilutex.yaml)  |
| Draft YAML SHA-256         | `244482f61ca17a2ce0b51c63e699d3c41c8be31fe34d7b1b8454580e2ca720ab`        |
| Generated at (UTC)         | `2026-12-06T20:23:32Z`                                                    |

Draft profiles and `readiness.profile: P1` remain **inference**, not a maintainer contract.

## Criteria (evaluator)

| Criterion        | Status  | Domain       | Blocking | Reason                |
| ---------------- | ------- | ------------ | -------- | --------------------- |
| CI-GATE-001      | UNKNOWN | delivery     | yes      | no evidence           |
| DIST-ARCH-001    | UNKNOWN | distribution | yes      | no evidence           |
| REPO-STRUCT-001  | PASS    | completeness | yes      | README and CI present |
| SEC-PRACTICE-001 | UNKNOWN | security     | yes      | sarif artifact absent |
| TEST-COV-001     | UNKNOWN | testing      | no       | no evidence           |
| TEST-UNIT-001    | UNKNOWN | testing      | yes      | junit artifact absent |

## Adapter outcomes

| Adapter    | Criterion        | Status  | Activated | Reason                                                |
| ---------- | ---------------- | ------- | --------- | ----------------------------------------------------- |
| structure  | REPO-STRUCT-001  | PASS    | yes       | README and CI present                                 |
| junit      | TEST-UNIT-001    | UNKNOWN | yes       | junit artifact absent                                 |
| sarif      | SEC-PRACTICE-001 | UNKNOWN | yes       | sarif artifact absent                                 |
| cyclonedx  | —                | UNKNOWN | yes       | cyclonedx artifact absent                             |
| skills     | SKILL-FORMAT-001 | UNKNOWN | yes       | no skills/*/SKILL.md under root                       |
| scorecard  | —                | UNKNOWN | no        | binary or API absent; Scorecard not activated in F2   |
| trivy      | —                | UNKNOWN | no        | Trivy/OSV binary absent; not activated in F2          |
| osv        | —                | UNKNOWN | no        | OSV scanner absent; not activated in F2               |
| nextest    | —                | UNKNOWN | no        | cargo-nextest binary absent; not activated in F2      |
| playwright | —                | UNKNOWN | no        | Playwright binary/browser absent; not activated in F2 |
| maven      | —                | UNKNOWN | no        | Maven/Java suite not executed in F2 offline scope     |
| mcp        | —                | UNKNOWN | no        | MCP inspector/runtime absent; not activated in F2     |
| linkml     | —                | UNKNOWN | no        | LinkML toolchain absent; not activated in F2          |
| linux-arch | —                | UNKNOWN | no        | Arch/Omarchy VM absent; not activated in F2           |
| debian     | —                | UNKNOWN | no        | Debian/Ubuntu VM absent; not activated in F2          |

## Artifacts in this directory

- [`inventory.json`](inventory.json) — discovery plan (paths redacted)
- [`evidence.json`](evidence.json) — adapter results (paths redacted; secrets scrubbed)
- [`readiness.json`](readiness.json) — evaluator scores
- [`meta.json`](meta.json) — classification metadata

## Evidence gaps / requests

- Staging artifacts for activated adapters that returned UNKNOWN (`junit`, `sarif`, `cyclonedx` when applicable).
- Maintainer confirmation of draft validation profiles before treating them as agreed.
- Inactive adapters (`scorecard`, `trivy`, `osv`, `nextest`, `playwright`, `maven`, `mcp`, `linkml`, `linux-arch`, `debian`) remain UNKNOWN by design until binaries/VMs are provisioned — do not convert absence into PASS.

## Out of scope

Reusable workflow callers (F5.1+), destructive `repo-standard` migration, GitHub issue creation, and `ci-gate` blocking.
