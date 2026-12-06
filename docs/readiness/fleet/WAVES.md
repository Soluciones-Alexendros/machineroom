# Fleet waves (F5 matrix stub)

Informative classification only. No destructive `repo-standard` migration in this PR.

| Wave                   | Products                                                                                  | Notes                                                                                                                                    |
| ---------------------- | ----------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| Pilots                 | machineroom, ilutex, afiladocs                                                            | Full offline pilots under `docs/readiness/pilots/`                                                                                       |
| Integrations (local)   | loghub, protonsuite-tools, zedazo, omnigramatekh, clienteafirma-alexendros, repo-standard | Offline audit packs here                                                                                                                 |
| Web (evidence request) | atlaps, frontvalencia, graficasnasve, vapelog                                             | No local checkout                                                                                                                        |
| Workflow               | reusable-readiness.yml                                                                    | F5.1 host; **required in machineroom** (#118 F6.1; `fail-on-blocking: false`). Fleet pilots: [`CALLERS.md`](CALLERS.md) Wave J         |

## F5.2–F5.4 status

| Item                      | Status                                                        |
| ------------------------- | ------------------------------------------------------------- |
| F5.2 oleada web           | Documented / `evidence_request` only — no destructive migrate |
| F5.3 oleada integraciones | Documented offline packs — no `repo-standard` migrate         |
| F5.4 oleada especializada | Documented — specialized gates stay owner-owned               |

## F5.5 / Wave I — `repo-standard`

| Item             | Status (2026-12-06)                                                                                          |
| ---------------- | ------------------------------------------------------------------------------------------------------------ |
| F5.5 consolidate | **Open** — inventory + migration ADR + no archive; see [`CALLERS.md`](CALLERS.md), [`ADR-F5.5-repo-standard-migration.md`](../ADR-F5.5-repo-standard-migration.md) |
| Archive gate     | Operator GO + non-workflow reference pass                                                                    |

## Wave J — fleet readiness callers

| Item              | Status                                                                                       |
| ----------------- | -------------------------------------------------------------------------------------------- |
| Cross-repo engine | `reusable-readiness.yml` dual checkout + `engine-ref` input                                 |
| Pilots            | `loghub`, `protonsuite-tools` — informational workflow; PR URLs in `CALLERS.md` tracking table |