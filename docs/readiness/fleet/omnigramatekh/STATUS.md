# Fleet status — omnigramatekh

Offline classification for Soluciones-Alexendros/omnigramatekh. **Not a release GO.** Absence of FAIL is not fleet PASS while blocking UNKNOWN criteria remain.

## Snapshot

| Field                      | Value                                                                                  |
| -------------------------- | -------------------------------------------------------------------------------------- |
| Classification             | `classified_offline_unknown_debt`                                                      |
| Evidence mode              | offline `audit` + `readiness` (F2 adapters)                                            |
| Audited commit             | `682ae350def5c60381e98385e0d743890d41df02`                                             |
| Maturity (CLI)             | `P1`                                                                                   |
| Policy digest              | `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b`              |
| Scores (R / E / D)         | 13.333333333333334 / 13.333333333333334 / 15.0                                         |
| Blocking failures          | 3 (UNKNOWN counts; never treat absence as PASS)                                        |
| Pending criteria           | 4                                                                                      |
| Draft profiles (discovery) | `common, python, node, release`                                                        |
| Wave hint                  | `F5.4-specialized`                                                                     |
| Draft YAML (F0.3)          | [`../../baseline/drafts/omnigramatekh.yaml`](../../baseline/drafts/omnigramatekh.yaml) |
| Draft YAML SHA-256         | `2929c62141dc4af07ecb8c15f869ceaba96be44a54807ae64ed2a52dd02556e8`                     |
| Generated at (UTC)         | `2026-12-06T22:42:46Z`                                                                 |

Draft profiles and `readiness.profile: P1` remain **inference**, not a maintainer contract.

## Criteria (evaluator)

| Criterion        | Status  | Domain       | Blocking | Reason                |
| ---------------- | ------- | ------------ | -------- | --------------------- |
| CI-GATE-001      | UNKNOWN | delivery     | yes      | no evidence           |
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

## Owner-owned gates (F5.4 specialized)

- **LinkML / knowledge corpus:** schema generation and corpus integrity are **owner-owned**; `linkml` adapter inactive offline → UNKNOWN, not PASS.
- **Scorecard workflow** observed in draft; offline Scorecard adapter inactive — attach CI/scorecard artifacts for delivery evidence.
- Maintainer review required before treating `validation_profiles` (`knowledge`, LinkML) as contract.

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
