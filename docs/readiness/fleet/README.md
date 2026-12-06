# Fleet readiness classification (Wave 2 Track F)

Offline `audit|readiness` packs for products with a local checkout, plus `evidence_request` STATUS for products without one. Not a release GO and not a fleet ranking.

| Product                                                                                   | Mode                                                                                        |
| ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| machineroom, ilutex, afiladocs                                                            | offline audit (+ full pilots under `../pilots/`)                                            |
| loghub, omnigramatekh, protonsuite-tools, repo-standard, zedazo, clienteafirma-alexendros | offline audit                                                                               |
| atlaps, frontvalencia, graficasnasve, vapelog                                             | evidence_request (checkout `~/Work/web/*`; offline pack deferred until CI/journey evidence) |

See [WAVES.md](WAVES.md) and fleet caller adoption [CALLERS.md](CALLERS.md). Rule: UNKNOWN/skip/absence is never PASS.
