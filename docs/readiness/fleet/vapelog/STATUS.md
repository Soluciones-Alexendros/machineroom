# Fleet status — vapelog

**Evidence requested.** No local checkout was found under `Work/vapelog` when Wave 2 Track F ran. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                      |
| --------------------------------- | -------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                       |
| Evidence mode                     | `missing_checkout` → `not_run`                                             |
| Verdict                           | `not_run` (explicit; not PASS)                                             |
| Wave hint                         | `F5.2-web`                                                                 |
| Inventory commit SHA (from draft) | `065bd313c6f379e9ef25f82142015f21b7dbdaed`                                 |
| Inventory tree SHA (from draft)   | `69e46c48174acea0022568c8d29bfdfeab98f1ea`                                 |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/vapelog.yaml`](../../baseline/drafts/vapelog.yaml) |
| Draft YAML SHA-256                | `0339a4c269bda8b46f007d69ec8b0721713ea4673c4e05a23cc289f15377d320`         |
| Generated at (UTC)                | `2026-12-06T20:23:44Z`                                                     |

Draft YAML remains **draft_inference** until maintainer review.

## Evidence request

1. Provide a local checkout (or operator-approved clone) and re-run offline `audit` / `readiness` with `--out` outside the checkout.
2. Or attach redacted `inventory.json`, `evidence.json`, and `readiness.json` from an informative CI run.
3. Confirm draft validation profiles in the draft YAML above.

## Artifacts in this directory

- [`meta.json`](meta.json) — classification metadata + evidence request
- No readiness/evidence JSON until evidence exists

## Out of scope

Mass clone without operator request; inventing PASS/FAIL; activating F5.2 callers before evidence lands.
