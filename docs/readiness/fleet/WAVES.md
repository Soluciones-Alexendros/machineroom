# Fleet waves (F5 matrix stub)

Informative classification only. No destructive `repo-standard` migration in this PR.

| Wave                   | Products                                                                                  | Notes                                              |
| ---------------------- | ----------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Pilots                 | machineroom, ilutex, afiladocs                                                            | Full offline pilots under `docs/readiness/pilots/` |
| Integrations (local)   | loghub, protonsuite-tools, zedazo, omnigramatekh, clienteafirma-alexendros, repo-standard | Offline audit packs here                           |
| Web (evidence request) | atlaps, frontvalencia, graficasnasve, vapelog                                             | No local checkout                                  |
| Workflow               | reusable-readiness.yml                                                                    | Present (F5.1 informational; outside ci-gate)      |

## F5.2–F5.4 status

| Item                      | Status                                                        |
| ------------------------- | ------------------------------------------------------------- |
| F5.2 oleada web           | Documented / `evidence_request` only — no destructive migrate |
| F5.3 oleada integraciones | Documented offline packs — no `repo-standard` migrate         |
| F5.4 oleada especializada | Documented — specialized gates stay owner-owned               |
