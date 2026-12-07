# 04. Macroplan ejecutable

Cada tarea se cierra con PR, evidencia y criterio de aceptación. Las dependencias son obligatorias; las tareas de una fase pueden paralelizarse si no comparten archivos. No se asignan fechas ni horas ficticias. Estimar tras F0. Prioridades R0–R3 según la especificación.

## F0 — Baseline y decisiones (sin cambios en consumidores)

- [x] F0.1 (R0): fijar commits y árboles de los 13 repos; obtener manifests, CI, settings accesibles y últimas ejecuciones. Aceptación: inventario reproducible con SHA y desconocidos explícitos. ([#103](https://github.com/Soluciones-Alexendros/machineroom/pull/103); [`baseline/inventory.json`](baseline/inventory.json))
- [x] F0.2 (R0): leer ADR, tests, registry, CLI y skills completos; identificar consumidores de repo-standard, incluidas referencias cruzadas y llamadas a reusable workflows. Aceptación: mapa de dependencias y ADR de propiedad del canon. (#103; [`baseline/canon-map.md`](baseline/canon-map.md), [`baseline/_uses-scan.json`](baseline/_uses-scan.json))
- [x] F0.3 (R1): acordar por proyecto funciones críticas, formatos, arquitecturas, sistemas soportados, perfiles y obligatoriedad. Aceptación: configuración revisada; sin targets inventados. (#103; [`baseline/drafts/`](baseline/drafts/) — inferencia, no contrato de mantenedor)
- [x] F0.4 (R1): inventariar analizadores existentes, versiones, licencias, formatos, permisos y coste; fijar versiones en lockfile/registro. Aceptación: matriz sin duplicidades injustificadas y comandos probados en sandbox. (#103; [`baseline/tools.json`](baseline/tools.json))
- [x] F0.5 (R0): reproducir H04 con test unitario; revisar si el caller puede omitir jobs. Aceptación: fixture roja reproducible o justificación documentada del alcance. (#103; [`baseline/h04/`](baseline/h04/), `tools/validate/ci_gate.py`)

Entregable: baseline versionada y ADR. Dependencias: ninguna. Stop si no se conocen contratos de ejecución, permisos o target.

## F1 — Contratos y fail-closed (depende de F0)

- [x] F1.1 (R0): corregir `ci_gate.py` y callers con lista explícita de requeridos. Tests: diccionario vacío, job ausente, skip permitido/no permitido, cancelación, hold, JSON inválido, éxito completo. No aceptar lista requerida vacía. ([#104](https://github.com/Soluciones-Alexendros/machineroom/pull/104); `tools/validate/ci_gate.py`, `tools/readiness/tests/test_evaluation.py`)
- [x] F1.2 (R1): implementar catálogo YAML, perfiles y esquemas JSON; generar referencia Markdown y prueba de paridad. (#104; `tools/readiness/catalog.py`, `tools/readiness/reporting/generate_reference.py`, [`criteria-reference.md`](criteria-reference.md))
- [x] F1.3 (R1): implementar evaluator determinista con estados, pesos, vigencia y digest. Tests: N/A justificado, D=0, evidencia de SHA ajeno, expiración, error de tool, criterio con varios targets, duplicación de perfil. (#104; `tools/readiness/evaluation/engine.py`)
- [x] F1.4 (R1): definir formato de evidencia y hallazgo; validar fixtures SARIF/JUnit/JSON/SBOM, input malformado y redacción de secretos. (#104; `tools/readiness/evidence/normalize.py`, `tools/readiness/tests/fixtures/`)
- [x] F1.5 (R1): ADR de excepciones, separación PR/release y política de cambios críticos. Mantener reglas existentes hasta aprobación. (#104; [`runbooks/exceptions.md`](runbooks/exceptions.md))

Entregable: librería de evaluación y gates probados. Aceptación: golden fixtures reproducibles, sin falso PASS; CI existente verde.

## F2 — Ejecución y adaptadores (depende de F1)

- [x] F2.1: reutilizar scan_repo.py y audit-repo.sh; detectar monorepos y generar plan de ejecución por perfiles. Test de discovery para los 13 árboles/fixtures. ([#107](https://github.com/Soluciones-Alexendros/machineroom/pull/107); `tools/readiness/discovery.py`, `tools/readiness/scan_bridge.py`, `tools/readiness/tests/test_discovery.py`)
- [ ] F2.2: implementar adaptadores transversales (Scorecard, SAST, SCA, secretos existentes, Actions, enlaces, licencia). Priorizar output de CI ya existente con metadatos completos. **Backlog adaptadores** — `pending_adapter` en [`pilots/SYNTHESIS.md`](pilots/SYNTHESIS.md): SARIF local / `SEC-PRACTICE-001`, CycloneDX sin `syft`, stubs `scorecard`/`trivy`/`osv` en `tools/readiness/adapters/inactive.py`; piloto #109–#113.
- [ ] F2.3: implementar perfiles node, rust, python, shell y web; ejecutar suites nativas y cobertura; evitar cambiar runner sin justificación. **Backlog adaptadores** — `pending_adapter`: `nextest`→JUnit (Ilutex #110), Vitest→JUnit (Afiladocs #112), `TEST-COV-001` sin adapter de cobertura; ver SYNTHESIS.
- [ ] F2.4: implementar Java, API/MCP, LinkML, skills y release conforme a contratos; revisión especializada para criptografía. **Backlog adaptadores** — `skills` activo en `tools/readiness/adapters/skills.py`; stubs `maven`/`mcp`/`linkml` inactivos + deuda F5.4 omnigramatekh/clienteafirma; ver SYNTHESIS.
- [ ] F2.5: implementar Arch y Debian/Ubuntu según targets declarados, VM desechable y matriz de paquetes; probar instalación, lanzamiento, actualización y desinstalación. **Backlog adaptadores** — `pending_adapter`: `linux-arch`/`debian` inactivos (QEMU/chroot/VM ausentes; Ilutex #110); no acreditar Debian sin prueba.
- [x] F2.6: CLI audit/readiness y exportaciones; pruebas de timeout, permisos, symlink, tool ausente, código de salida, output truncado y escritura atómica. (#107; `tools/readiness/cli.py`, `tools/readiness/runner.py`, `tools/readiness/tests/test_readiness_cli.py`; piloto offline #109)

Entregable: auditoría local reproducible. Aceptación: cada adaptador activado tiene fixture PASS/FAIL/ERROR; evidencia sin secretos; ninguna ejecución no autorizada sobre host.

## F3 — Pilotos (depende de F2; no activar bloqueo global)

- [x] F3.1: Machineroom: ejecutar su suite y el auditor sobre sí mismo; comparar con run-validation.sh, corregir discrepancias; evaluar triggers y restricciones por harness. (offline pilot #109; harness/VM debt → pending_adapter)
- [x] F3.2: Ilutex: build Rust/Tauri y paquetes declarados; validar PKGBUILD en chroot, VM Arch/Omarchy, CLI/GUI, tray y npm. No declarar Debian/Ubuntu soportado sin prueba. (offline pilot #110; QEMU/chroot/nextest/linux-arch → pending_adapter)
- [x] F3.3: Afiladocs: ejecutar Vitest/Playwright y pruebas RLS/migraciones con fixtures; convertir PRODUCCION-P0.md en criterios concretos tras revisar su contenido. (offline pilot #112; Vitest→junit/Playwright/RLS → pending_adapter)
- [x] F3.4: comparar resultados contra CI actual, revisar falsos positivos y negativos, rendimiento, coste y calidad de evidencias. Aceptación: discrepancias explicadas y cada criterio obligatorio probado o explícitamente pendiente. ([`pilots/SYNTHESIS.md`](pilots/SYNTHESIS.md); human GO 2026-12-06)

Entregable: tres informes reales y roadmaps preliminares. No exige que los productos estén ya terminados: exige que el auditor los evalúe correctamente.

## F4 — Planificación correctiva (depende de F1/F3)

- [x] F4.1: deduplicar findings y vincularlos a criterios, evidence IDs y ubicaciones. ([#111](https://github.com/Soluciones-Alexendros/machineroom/pull/111); `tools/readiness/findings/dedup.py`, `tools/readiness/tests/test_findings_dedup.py`)
- [x] F4.2: implementar DAG, prioridad y detección de ciclos; tests de orden estable y dependencias de distintas prioridades. (#111; `tools/readiness/planning/dag.py`, `tools/readiness/tests/test_planning_dag.py`)
- [x] F4.3: integrar project-definition-of-done y plan-agentic-loop como consumidores; validar salida IA contra esquema y prohibir cambios del estado de pruebas. ([#115](https://github.com/Soluciones-Alexendros/machineroom/pull/115); `tools/readiness/reporting/consumers.py`)
- [x] F4.4: generar report.md, roadmap.md, JSON y propuestas de issues; dry-run, fingerprint, actualización idempotente y aprobación previa a escritura. (#115; `tools/readiness/reporting/{report,roadmap,proposals}.py`, `tools/readiness/tests/test_reporting_roadmap.py`)
- [x] F4.5: verificar un ciclo completo detectar → planificar → PR → revalidar → cerrar hallazgo en fixture controlada. (#115; `tools/readiness/reporting/cycle.py`, fixture `tools/readiness/tests/fixtures/roadmap_cycle.json`)

Entregable: roadmap accionable, trazable y sin duplicados. Aceptación: ninguna tarea bloqueante sin prueba de aceptación ni evidencia; hipótesis etiquetadas.

## F5 — Despliegue por oleadas (depende de F3/F4)

- [x] F5.1: workflow reutilizable pin SHA, permisos mínimos, artifact fallback y modo informativo. Probar PR fork, cancelación y ausencia de evidencia. (`reusable-readiness.yml`; F6.1 lo promueve a required en este repo)
- [x] F5.2: oleada web: atlaps, graficasnasve, frontvalencia, vapelog. Packs `evidence_request` refrescados en `docs/readiness/fleet/` (checkout local + URLs/journeys pedidos; verdict `not_run`, sin PASS inventado).
- [x] F5.3: oleada integraciones: protonsuite-tools, loghub, zedazo. Re-auditoría offline 2026-12-06 @ HEAD local; packs en `docs/readiness/fleet/` (deuda UNKNOWN bloqueante documentada; sin migrate).
- [x] F5.4: oleada especializada: omnigramatekh y clienteafirma-alexendros. Packs offline refrescados + notas owner-owned (LinkML/corpus; firmas cripto); sin PASS criptográfico sin evidencia.
- [ ] F5.5: consolidar repo-standard tras migrar consumidores; conservar tags y compatibilidad mientras sean necesarios; archivar solo con autorización. **Progreso Wave I:** inventario F0.2 confirmado (0 product pins remotos); plan en [`fleet/CALLERS.md`](fleet/CALLERS.md) + [`ADR-F5.5-repo-standard-migration.md`](ADR-F5.5-repo-standard-migration.md); sin archivar.
- [x] F5.6: publicar informe de flota, con perfil y denominador por repo, SHA y antigüedad de evidencia. No comparar rankings absolutos entre perfiles. (`docs/readiness/fleet/` + pilots; oleadas destructivas siguen abiertas)

Entregable: 13 repos con estado conocido o excepción documentada; cero cambio destructivo de canon. Rollback: revertir caller al SHA previo y modo informativo; preservar informes.

## F6 — Gates y operación (depende de F5)

- [x] F6.1: activar no-regresión en PR y `ci-gate` requerido conforme a ADR y permisos; deuda inicial registrada, no blanqueada. ([`ADR-F6.1-required-gate.md`](ADR-F6.1-required-gate.md); `fail-on-blocking=true` tras burn-down Wave B + GO Wave C)
- [x] F6.2: release gate verifica hash, firma/procedencia, SBOM, instalación real y DoD; tests de artefacto incorrecto y expiración. (`verify-release` dry-run por defecto; `--install` valida artefacto real + smoke extract en tmpdir)
- [x] F6.3: ejecución semanal de seguridad/madurez, actualizar roadmap, TTL y herramientas; controlar costes y concurrencia; evitar tormenta de issues. (`.github/workflows/readiness-weekly.yml` + runbook; opt-out `vars.READINESS_WEEKLY_DISABLED`)
- [x] F6.4: documentar runbooks de fallo del auditor, rollback, incidentes, excepciones y actualización de reglas. (`docs/readiness/runbooks/`)
- [x] F6.5: revisión final humana: seguridad, licencias, UX, criptografía y requisitos de producto no automatizables. Aprobación formal del sistema, no certificación externa. (GO operador 2026-12-06; no es certificación externa)

## Calendario de ejecución propuesto (sin duración comprometida)

| Evento  | Alcance                                                   | Resultado                      |
| ------- | --------------------------------------------------------- | ------------------------------ |
| Local   | lint, contratos y pruebas rápidas                         | feedback antes de PR           |
| PR      | quality/test/build/smoke y no-regresión                   | ci-gate                        |
| Merge   | integración y baseline                                    | evidence por SHA               |
| Semanal | vulnerabilidades, Scorecard, deuda y evidencias caducadas | informe de flota               |
| Release | artefacto exacto, matriz OS/arch, seguridad y DoD         | GO / NO-GO / GO_WITH_EXCEPTION |

## Definition of Done del propio proyecto Readiness Engine

GO operador 2026-12-06 (aprobación formal del sistema en `machineroom`; residual F5.2–F5.5 / cron / `fail-on-blocking` / install real fuera de este cierre).

- [x] Contratos versionados, sin duplicación del canon ni interfaces rotas.
- [x] Casos negativos prueban ausencia de falsos PASS, errores, skips y evidencia obsoleta.
- [x] Todos los adaptadores activos poseen tests y documentación de versión/licencia.
- [x] Los 13 repos quedan clasificados; todo requisito pendiente tiene tarea y evidencia o petición de evidencia.
- [x] Tres pilotos reproducibles con resultados contrastados y revisión humana.
- [x] Cada release soportada se valida sobre el artefacto real y targets declarados. (`verify-release --install` + tests de sesión; CI release sigue siendo fuente canónica para cosign/attestation)
- [x] El agente no puede cambiar veredictos ni ejecutar mutaciones sin autorización.
- [x] Rollback probado, informe legible y JSON validado, runbooks y mantenimiento asignado.
