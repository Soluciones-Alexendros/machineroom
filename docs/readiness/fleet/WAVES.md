# Fleet waves (F5 matrix stub)

Informative classification only. No destructive `repo-standard` migration in this PR.

| Wave                   | Products                                                                                  | Notes                                              |
| ---------------------- | ----------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Pilots                 | machineroom, ilutex, afiladocs                                                            | Full offline pilots under `docs/readiness/pilots/` |
| Integrations (local)   | loghub, protonsuite-tools, zedazo, omnigramatekh, clienteafirma-alexendros, repo-standard | Offline audit packs here                           |
| Web (evidence request) | atlaps, frontvalencia, graficasnasve, vapelog                                             | No local checkout                                  |
| Workflow               | reusable-readiness.yml                                                                    | Present (#116 F5.1); **required in machineroom** via job `readiness` in `ci.yml` and `ci-gate` (#118 F6.1; **`fail-on-blocking: true`** since Wave C GO 2026-12-06, post #121 burn-down) |

## F5.2–F5.4 status

| Item                      | Status                                                        |
| ------------------------- | ------------------------------------------------------------- |
| F5.2 oleada web           | Documented / `evidence_request` only — no destructive migrate |
| F5.3 oleada integraciones | Documented offline packs — no `repo-standard` migrate         |
| F5.4 oleada especializada | Documented — specialized gates stay owner-owned               |
