# Fleet status — frontvalencia

**Evidence requested.** No local checkout was found under `Work/frontvalencia` when Wave 2 Track F ran. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                                  |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                                   |
| Evidence mode                     | `missing_checkout` → `not_run`                                                         |
| Verdict                           | `not_run` (explicit; not PASS)                                                         |
| Wave hint                         | `F5.2-web`                                                                             |
| Inventory commit SHA (from draft) | `0b27f0bd8f505df6d2af49ccea6d2ca4d7283999`                                             |
| Inventory tree SHA (from draft)   | `c0fe9ff4e4d88b69e8498e30aec17c0ee0f4a355`                                             |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/frontvalencia.yaml`](../../baseline/drafts/frontvalencia.yaml) |
| Draft YAML SHA-256                | `8d6b645aee19ec349a5fbf56a70aadba5f0a2b8dcc5fa189c00425222ea3c7dd`                     |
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
