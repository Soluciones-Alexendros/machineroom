# 01. Inventario y diagnóstico

## 1. Instantánea observada

Fuente: API GitHub, listado de repositorios de Soluciones-Alexendros y árboles recursivos de ramas predeterminadas; todos devolvieron `truncated=false`. Los SHA son de árboles Git, no de commits. Conteo de workflows: archivos directamente bajo `.github/workflows/`; no equivale a workflows habilitados ni exitosos.

| Repo                     | Rama   | SHA árbol                                | Entradas | CI archivos | Perfil propuesto               |
| ------------------------ | ------ | ---------------------------------------- | -------: | ----------: | ------------------------------ |
| afiladocs                | main   | 20d35eafe9ef003f84aa5f4094f2734b273823ed |      467 |           2 | web, datos                     |
| protonsuite-tools        | main   | 134155edf851cca83f5d2aa7ce4d099e907ea27c |      389 |          11 | node, MCP, contenedores        |
| atlaps                   | main   | 684d80b3c0325ba52ac8418fc961c99c6d3197f3 |      306 |           1 | web, monorepo                  |
| graficasnasve            | main   | 8ddf84315d6d1ae3009a4331308e5741c51e8736 |      225 |           2 | web, datos                     |
| zedazo                   | main   | 5518094ad7f6e174aeef081950fda7124cc1fb78 |      477 |          12 | rust, desktop, API, web        |
| frontvalencia            | main   | 0b27f0bd8f505df6d2af49ccea6d2ca4d7283999 |      267 |           3 | web, CMS                       |
| ilutex                   | main   | d444d080eadea8e59348f44a98ec751929dd7daa |      248 |           7 | rust, desktop, Linux packaging |
| clienteafirma-alexendros | master | 93aa30a5c695ab26216a129bfccfd62f37256350 |     5329 |          11 | java, criptografía             |
| repo-standard            | main   | d50fe8c76ca3570d4c36818ddea280ef90f2e8e1 |       80 |           6 | canon legado                   |
| machineroom              | main   | f0b7ff832d7b30faa39359a8f08597a99d236c5b |      717 |           7 | python, node, skills           |
| vapelog                  | main   | 065bd313c6f379e9ef25f82142015f21b7dbdaed |     1000 |           2 | web                            |
| loghub                   | main   | 6ed6b30f788fc719cde27930521184f3d2812f55 |      185 |           2 | rust, CLI, TUI, API, MCP       |
| omnigramatekh            | main   | 682ae350def5c60381e98385e0d743890d41df02 |      162 |           2 | conocimiento, python, node     |
| Total                    |        |                                          |     9852 |          68 |                                |

No se incluyen repositorios inaccesibles, personales o de otras organizaciones. No inferir cobertura de la presencia de carpetas `tests`: Ilutex tiene `scripts/test_check_installed.py` y puede contener tests inline Rust.

## 2. Matriz de intervención por repositorio

Cada fila distingue evidencia observada de pruebas propuestas. Criticidad es preliminar, no clasificación certificada de riesgo.

| Repo / criticidad                  | Evidencia observada                                                                                                              | Validadores y prioridad de producto                                            | Aceptación específica                                                                                                                           |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| afiladocs / alta                   | Next, Prisma, Supabase, Playwright, Vitest, PRODUCCION-P0.md, Gitleaks config                                                    | Vitest, Playwright, pgTAP, Knip, axe-core                                      | Flujos críticos de documentos, RLS multiusuario, migraciones y restauración en datos sintéticos                                                 |
| protonsuite-tools / alta           | conectores, Dockerfiles, tests, server.json, Knip, OSV, workflows integration/quality/security/scorecard, specs/production-close | Vitest, MCP Inspector, contratos automatizados, Trivy; Schemathesis si OpenAPI | Autorización, errores de conectores, timeouts, reintentos, idempotencia, fixtures sin credenciales reales                                       |
| atlaps / media                     | Next, workspace pnpm, Vitest, Playwright, OSV                                                                                    | Vitest, Playwright, Knip, axe-core                                             | Compilación de cada paquete, contratos entre paquetes y journeys definidos                                                                      |
| graficasnasve / media              | Next, Supabase, CHECKLIST-PROD.md, AUDITORIA-SEM-SEO.md, CI/deploy                                                               | Playwright, Lighthouse CI, axe-core, pgTAP si hay políticas                    | Formularios y journeys comerciales, RLS, SEO técnico y presupuesto de rendimiento                                                               |
| zedazo / alta                      | workspace Rust, Tauri, web, CardDAV, deny.toml, release-validation, SBOM, docs/security/audit-2026                               | nextest, llvm-cov, cargo-deny, Schemathesis si OpenAPI, QEMU                   | Contratos API/CardDAV, validación de artefactos, instalación/actualización y regresiones                                                        |
| frontvalencia / media              | Astro config, apps/cms, packages/quality, turbo, lighthouse workflow, performance-budget.json                                    | Playwright, Vitest, axe-core, LHCI                                             | Contratos CMS-web, render, enlaces, contenidos y presupuesto existente                                                                          |
| ilutex / alta                      | Rust, Tauri, npm linux-arm64/x64, PKGBUILD AUR/Omarchy, scripts/check-installed.sh, benchmark y release                          | nextest, llvm-cov, cargo-mutants, namcap, devtools, QEMU                       | Instalar paquete real, lanzar CLI/GUI, tray, i18n, actualizar/desinstalar; validar cada arquitectura declarada                                  |
| clienteafirma-alexendros / crítica | módulos Maven de criptografía, workflow interop, accessibility, baseline y CodeQL/Semgrep                                        | JUnit, JaCoCo, SpotBugs, PIT selectivo, corpus de interoperabilidad            | Firmar y verificar corpus válido e inválido, certificados expirados/revocados según política, regresión upstream, revisión humana criptográfica |
| repo-standard / media              | scripts/check-structure.sh, reusable-node/python/rust/static, ADR ci-gate                                                        | actionlint, zizmor, Bats, Lychee                                               | Inventariar consumidores, migrar referencias y confirmar ausencia de dependencias antes de archivar                                             |
| machineroom / crítica              | tools/validate, contracts, registry, skills/evals, run-validation.sh, pytest, Ruff y mypy configs                                | pytest, Ruff, mypy, JSON Schema, Bats, evals                                   | Golden fixtures de auditoría, rutas de skills, compatibilidad de harnesses y fail-closed                                                        |
| vapelog / media                    | Vite, Playwright matrix/preview, ESLint, CI/security                                                                             | Playwright, Vitest si procede, axe-core, LHCI                                  | Journeys y persistencia, matriz de navegadores, acceso y recuperación                                                                           |
| loghub / alta                      | crates core/api/cli/mcp/tui, deny.toml, audit/ci                                                                                 | nextest, llvm-cov, Criterion, MCP Inspector, contratos                         | Registros malformados y grandes volúmenes, límites de memoria, CLI/TUI y MCP                                                                    |
| omnigramatekh / alta               | pyproject, Node, LinkML scripts, check_contracts.py, check_links.py, SPEC-mejora-*                                               | LinkML, pytest, JSON Schema, Lychee, Playwright                                | Integridad semántica y referencial, fixtures inválidas, render del sitio y contratos                                                            |

Arch/Omarchy se observa explícitamente en Ilutex. Debian/Ubuntu se incorpora solo donde el mantenedor declare soporte y formato; no exigir `.deb` a un proyecto web ni asumir que ya existe.

## 3. Hallazgos sobre infraestructura central

| ID  | Hallazgo                                                                                 | Evidencia                                                    | Acción                                                                            |
| --- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------ | --------------------------------------------------------------------------------- |
| H01 | Machineroom se declara host del canon antes alojado en repo-standard                     | README de Machineroom, checkout 10.1.0                       | Consolidar referencias sin eliminar consumidores existentes                       |
| H02 | Catálogo DoD humano con Met/Partial/Missing                                              | skills/project-definition-of-done/references/dod-criteria.md | Catálogo ejecutable con evidencias, UNKNOWN y ERROR                               |
| H03 | audit-repo.sh ejecuta scan_repo.py y check-product-structure.sh                          | script completo                                              | Reutilizar discovery y añadir adaptadores, no duplicarlo                          |
| H04 | evaluate({}, set(), False) devuelve éxito por ausencia de entradas en el bucle           | tools/validate/ci_gate.py, función evaluate                  | Exigir conjunto explícito de jobs requeridos y rechazar ausencias; probar callers |
| H05 | Hay workflows reutilizables en ambos repos                                               | árboles Git                                                  | Migración por SHA y comprobación de paridad                                       |
| H06 | repo-standard README todavía referencia Iniciativas-Alexendros                           | README                                                       | Verificar enlaces, ownership y badge; corregir referencias obsoletas confirmadas  |
| H07 | Canon fija Renovate, GitGuardian, cobertura 70% y 80% en módulos críticos, único ci-gate | README repo-standard                                         | Preservar decisiones o modificar mediante ADR                                     |

H04 es un defecto lógico comprobable por lectura, no una prueba de explotación ni de que el workflow real pueda pasarle un objeto vacío. Reproducir mediante test unitario antes de corregir. La política de auto-merge sin approvals está documentada en el canon; valorar excepción para criptografía, seguridad y cambios al auditor mediante ADR, sin cambiarla silenciosamente.

## 4. Archivos a reutilizar

- `skills/project-status/scripts/{audit-repo.sh,scan_repo.py,check-product-structure.sh}`.
- `skills/project-definition-of-done/references/dod-criteria.md`.
- `skills/plan-agentic-loop/` y `skills/plan-spec-driven/`.
- `tools/validate/{ci_gate.py,license_gate.py,release_coherence.py,skill_spec.py,skill_links.py,contract_parity.py}`.
- `tools/contracts/validate_contracts.py`, `tools/execution/registry.yaml`, `tools/harness/policy.py`.
- `stacks/`, `templates/product/`, `.github/workflows/reusable-*.yml` y `run-validation.sh`.

Fuentes directas en [05-referencias.md](05-referencias.md). La implementación deberá leer sus contratos y tests completos antes de mover o renombrar cualquier archivo.
