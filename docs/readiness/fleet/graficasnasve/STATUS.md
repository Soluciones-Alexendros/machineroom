# Fleet status — graficasnasve

**Evidence requested (F5.2 web).** Local checkout exists at `web/graficasnasve`; offline fleet pack is **not** promoted to PASS. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                                  |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                                   |
| Evidence mode                     | `checkout_present_offline_not_run` → `not_run`                                         |
| Verdict                           | `not_run` (explicit; not PASS)                                                         |
| Wave hint                         | `F5.2-web`                                                                             |
| Local checkout path               | `web/graficasnasve`                                                                    |
| Local checkout commit             | `f138d463859a095926e95ca2f0c9a81cdd605dc3`                                             |
| Inventory commit SHA (from draft) | `f138d463859a095926e95ca2f0c9a81cdd605dc3`                                             |
| Inventory tree SHA                | `58bca03fc380aaff56c1d487941ad621787385ab`                                             |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/graficasnasve.yaml`](../../baseline/drafts/graficasnasve.yaml) |
| Draft YAML SHA-256                | `34a18a3064ae1562e8dfa0a4fa0fe02bad4feebab105632aabfdfd9ed202cab8`                     |
| GitHub (canonical)                | `Soluciones-Alexendros/graficasnasve`                                                  |
| Generated at (UTC)                | `2026-12-06T22:42:46Z`                                                                 |

Draft YAML remains **draft_inference** until maintainer review.

## Evidence request

1. Run offline `audit` / `readiness` from `web/graficasnasve` with `--out` outside the checkout (or attach redacted JSON from informative CI).
2. Staged **junit**, **sarif**, and **cyclonedx** (when applicable) from CI — UNKNOWN adapters stay non-PASS until artifacts land.
3. **Journeys / budgets:** Vercel deploy + CI; performance budgets not evidenced offline.
4. **URLs** (operator confirm live):
   - https://ecommerce-graficasnasve.vercel.app
5. Confirm draft validation profiles in the draft YAML above.

## Artifacts in this directory

- [`meta.json`](meta.json) — classification metadata + evidence request
- No `readiness.json` / `evidence.json` in fleet until staged evidence is ingested (no invented PASS)

## Out of scope

Mass clone without operator request; inventing PASS/FAIL; activating F5.2 reusable callers before evidence lands; destructive migrate.
