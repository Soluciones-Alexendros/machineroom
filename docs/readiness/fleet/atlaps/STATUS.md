# Fleet status — atlaps

**Evidence requested.** No local checkout was found under `Work/atlaps` when Wave 2 Track F ran. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                    |
| --------------------------------- | ------------------------------------------------------------------------ |
| Classification                    | `evidence_requested`                                                     |
| Evidence mode                     | `missing_checkout` → `not_run`                                           |
| Verdict                           | `not_run` (explicit; not PASS)                                           |
| Wave hint                         | `F5.2-web`                                                               |
| Inventory commit SHA (from draft) | `684d80b3c0325ba52ac8418fc961c99c6d3197f3`                               |
| Inventory tree SHA (from draft)   | `57fd8678e55a37a8c9c571ba9b35ee2e8b98ffe6`                               |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/atlaps.yaml`](../../baseline/drafts/atlaps.yaml) |
| Draft YAML SHA-256                | `e4229e6a71b1c0720c541f784c805c6c55c98a86ca9194594964dc0f79dbc173`       |
| Generated at (UTC)                | `2026-12-06T20:23:44Z`                                                   |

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
