# Fleet status — graficasnasve

**Evidence requested.** No local checkout was found under `Work/graficasnasve` when Wave 2 Track F ran. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                                  |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                                   |
| Evidence mode                     | `missing_checkout` → `not_run`                                                         |
| Verdict                           | `not_run` (explicit; not PASS)                                                         |
| Wave hint                         | `F5.2-web`                                                                             |
| Inventory commit SHA (from draft) | `8ddf84315d6d1ae3009a4331308e5741c51e8736`                                             |
| Inventory tree SHA (from draft)   | `9af13a9cb575c4832f59a27483c5717a7d2c7ed9`                                             |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/graficasnasve.yaml`](../../baseline/drafts/graficasnasve.yaml) |
| Draft YAML SHA-256                | `34a18a3064ae1562e8dfa0a4fa0fe02bad4feebab105632aabfdfd9ed202cab8`                     |
| Generated at (UTC)                | `2026-12-06T20:23:44Z`                                                                 |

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
