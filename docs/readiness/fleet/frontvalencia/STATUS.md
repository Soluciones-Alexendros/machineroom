# Fleet status — frontvalencia

**Evidence requested (F5.2 web).** Local checkout exists at `web/frontvalencia`; offline fleet pack is **not** promoted to PASS. Verdict is `not_run` — **never PASS by absence**.

## Snapshot

| Field                             | Value                                                                                  |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| Classification                    | `evidence_requested`                                                                   |
| Evidence mode                     | `checkout_present_offline_not_run` → `not_run`                                         |
| Verdict                           | `not_run` (explicit; not PASS)                                                         |
| Wave hint                         | `F5.2-web`                                                                             |
| Local checkout path               | `web/frontvalencia`                                                                    |
| Local checkout commit             | `61b196b869d72edaa7f34c829d9d9ec8c246637f`                                             |
| Inventory commit SHA (from draft) | `61b196b869d72edaa7f34c829d9d9ec8c246637f`                                             |
| Inventory tree SHA                | `517009b86641bd7c0268297545237f6737ce797a`                                             |
| Draft YAML (F0.3)                 | [`../../baseline/drafts/frontvalencia.yaml`](../../baseline/drafts/frontvalencia.yaml) |
| Draft YAML SHA-256                | `8d6b645aee19ec349a5fbf56a70aadba5f0a2b8dcc5fa189c00425222ea3c7dd`                     |
| GitHub (canonical)                | `Soluciones-Alexendros/frontvalencia`                                                  |
| Generated at (UTC)                | `2026-12-06T22:42:46Z`                                                                 |

Draft YAML remains **draft_inference** until maintainer review.

## Evidence request

1. Run offline `audit` / `readiness` from `web/frontvalencia` with `--out` outside the checkout (or attach redacted JSON from informative CI).
2. Staged **junit**, **sarif**, and **cyclonedx** (when applicable) from CI — UNKNOWN adapters stay non-PASS until artifacts land.
3. **Journeys / budgets:** CI workflow badge present; attach journey artifacts from informative CI.
4. **URLs** (operator confirm live):
   - https://github.com/Soluciones-Alexendros/website-frontvalencia
5. Confirm draft validation profiles in the draft YAML above.

## Artifacts in this directory

- [`meta.json`](meta.json) — classification metadata + evidence request
- No `readiness.json` / `evidence.json` in fleet until staged evidence is ingested (no invented PASS)

## Out of scope

Mass clone without operator request; inventing PASS/FAIL; activating F5.2 reusable callers before evidence lands; destructive migrate.
