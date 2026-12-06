# Fleet waves (F5 matrix stub)

Informative classification only. No destructive `repo-standard` migration in this PR.

| Wave                   | Products                                                                                  | Notes                                                                                    |
| ---------------------- | ----------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| Pilots                 | machineroom, ilutex, afiladocs                                                            | Full offline pilots under `docs/readiness/pilots/`                                       |
| Integrations (local)   | loghub, protonsuite-tools, zedazo, omnigramatekh, clienteafirma-alexendros, repo-standard | Offline audit packs here                                                                 |
| Web (evidence request) | atlaps, frontvalencia, graficasnasve, vapelog                                             | Checkout under `~/Work/web/*`; F5.2 pack = `evidence_request` until CI/journey artifacts |
| Workflow               | reusable-readiness.yml                                                                    | Present (F5.1 informational; outside ci-gate)                                            |

## F5.2–F5.4 status

| Item                      | Status                                                                                                        |
| ------------------------- | ------------------------------------------------------------------------------------------------------------- |
| F5.2 oleada web           | Refreshed `evidence_request` packs (2026-12-06); local checkout noted; no fleet PASS — no destructive migrate |
| F5.3 oleada integraciones | Offline packs re-audited @ current HEAD (2026-12-06); blocking UNKNOWN debt — no `repo-standard` migrate      |
| F5.4 oleada especializada | Offline packs refreshed + owner-owned gate notes (LinkML / crypto); no PASS without staged evidence           |
