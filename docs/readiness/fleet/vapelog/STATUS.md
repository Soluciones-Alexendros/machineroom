# Fleet status — vapelog

**Evidence requested (F5.2 web).** Local checkout exists at `web/vapelog`; offline fleet pack is **not** promoted to PASS. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                      |
| --------------------------------- | -------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                       |
| Evidence mode                     | `checkout_present_offline_not_run` → `not_run`                             |
| Verdict                           | `not_run` (explicit; not PASS)                                             |
| Wave hint                         | `F5.2-web`                                                                 |
| Local checkout path               | `web/vapelog`                                                              |
| Local checkout commit             | `065bd313c6f379e9ef25f82142015f21b7dbdaed`                                 |
| Inventory commit SHA (from draft) | `065bd313c6f379e9ef25f82142015f21b7dbdaed`                                 |
| Inventory tree SHA                | `69e46c48174acea0022568c8d29bfdfeab98f1ea`                                 |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/vapelog.yaml`](../../baseline/drafts/vapelog.yaml) |
| Draft YAML SHA-256                | `0339a4c269bda8b46f007d69ec8b0721713ea4673c4e05a23cc289f15377d320`         |
| GitHub (canonical)                | `Soluciones-Alexendros/vapelog`                                            |
| Generated at (UTC)                | `2026-12-06T22:42:46Z`                                                     |

Draft YAML remains **draft_inference** until maintainer review.

## Evidence request

1. Run offline `audit` / `readiness` from `web/vapelog` with `--out` outside the checkout (or attach redacted JSON from informative CI).
2. Staged **junit**, **sarif**, and **cyclonedx** (when applicable) from CI — UNKNOWN adapters stay non-PASS until artifacts land.
3. **Journeys / budgets:** docs/guides/testing.md; preview merge runbooks — attach CI journey exports.
4. **URLs** (operator confirm live):
   - https://vapelog-alexendros.vercel.app
5. Confirm draft validation profiles in the draft YAML above.

## Artifacts in this directory

- [`meta.json`](meta.json) — classification metadata + evidence request
- No `readiness.json` / `evidence.json` in fleet until staged evidence is ingested (no invented PASS)

## Out of scope

Mass clone without operator request; inventing PASS/FAIL; activating F5.2 reusable callers before evidence lands; destructive migrate.
