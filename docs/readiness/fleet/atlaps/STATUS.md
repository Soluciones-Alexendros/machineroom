# Fleet status — atlaps

**Evidence requested (F5.2 web).** Local checkout exists at `web/atlaps`; offline fleet pack is **not** promoted to PASS. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                    |
| --------------------------------- | ------------------------------------------------------------------------ |
| Classification                    | `evidence_requested`                                                     |
| Evidence mode                     | `checkout_present_offline_not_run` → `not_run`                           |
| Verdict                           | `not_run` (explicit; not PASS)                                           |
| Wave hint                         | `F5.2-web`                                                               |
| Local checkout path               | `web/atlaps`                                                             |
| Local checkout commit             | `24a88afaaec3e418ce60f024c032ecc50c8aa2fc`                               |
| Inventory commit SHA (from draft) | `24a88afaaec3e418ce60f024c032ecc50c8aa2fc`                               |
| Inventory tree SHA                | `3f8b1ac1e482736d9b764637c15adc2d13d50b4d`                               |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/atlaps.yaml`](../../baseline/drafts/atlaps.yaml) |
| Draft YAML SHA-256                | `e4229e6a71b1c0720c541f784c805c6c55c98a86ca9194594964dc0f79dbc173`       |
| GitHub (canonical)                | `Soluciones-Alexendros/atlaps`                                           |
| Generated at (UTC)                | `2026-12-06T22:42:46Z`                                                   |

Draft YAML remains **draft_inference** until maintainer review.

## Evidence request

1. Run offline `audit` / `readiness` from `web/atlaps` with `--out` outside the checkout (or attach redacted JSON from informative CI).
2. Staged **junit**, **sarif**, and **cyclonedx** (when applicable) from CI — UNKNOWN adapters stay non-PASS until artifacts land.
3. **Journeys / budgets:** Playwright / E2E if present in CI; confirm in repo workflows.
4. **URLs** (operator confirm live):
   - https://github.com/Soluciones-Alexendros/saas-atlaps (private)
   - http://localhost:3000 (local dev)
5. Confirm draft validation profiles in the draft YAML above.

## Artifacts in this directory

- [`meta.json`](meta.json) — classification metadata + evidence request
- No `readiness.json` / `evidence.json` in fleet until staged evidence is ingested (no invented PASS)

## Out of scope

Mass clone without operator request; inventing PASS/FAIL; activating F5.2 reusable callers before evidence lands; destructive migrate.
