# Plan: cierre del Definition of Done de Machineroom (núcleo Rust)

> Plan canónico de este incremento. Fuente de verdad. No crear trackers paralelos.
> Base: `main` con producto **10.1.4** (release `v10.1.4` publicada).

## Objetivo

Cerrar el DoD con un núcleo `mr`/`mr-mcp` nativo, instalación de un paso sin
Python ni `uv` en el host, release coherente, doctor reparador con rollback,
enrutado híbrido y rutinas de auditoría/diagnóstico nativas.

## Decisiones cerradas

| #   | Decisión             | Valor                                                              |
| --- | -------------------- | ------------------------------------------------------------------ |
| D1  | Estrategia           | Opción A: migración total a Rust en `runtime/`                     |
| D2  | Corpus del router    | Nativo en Rust; `intent-map.yaml` se consume como dato             |
| D3  | Logs/issue #108      | Analizados con `gh`; la regresión era anterior a #105              |
| D4  | Equivalencia P1 host | ADR-0024 en `docs/architecture/decisions/`, estado Proposed        |
| D5  | Fixtures de harness  | Layouts generados en tests de `runtime/tests/`                     |
| D6  | Versión única        | `README`, `CHANGELOG`, `package.json`, `runtime/Cargo.toml` y lock |

## Estado por fase

### Fase 1 — Release y coherencia de versiones

| Tarea                               | Estado        | Evidencia                                                                                                                                                                     |
| ----------------------------------- | ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| T1.1 Arch canary #108               | Hecho (local) | La VM Arch pinnada pasa (`MACHINEROOM_ARCH_SANDBOX_PASS`); el fallo de `47656541959` precede a #105, que ya corrige el fixture. Falta el verde del próximo nightly en `main`. |
| T1.2 Paridad de versión             | Hecho         | `runtime/Cargo.toml`/`Cargo.lock` en 10.1.4; `mr validate --versions`; `release_coherence.py` cubre Cargo.                                                                    |
| T1.3 `release lock`/`verify` nativo | Hecho         | `machineroom.lock` byte-idéntico al generador Python; `release.yml` ya no usa Python para inventario ni payload.                                                              |

### Fase 2 — Doctor reparador e instalación única

| Tarea                                 | Estado | Evidencia                                                                                                                                    |
| ------------------------------------- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| T2.1 `doctor --fix --verify`          | Hecho  | Repara enlaces, comprueba digest de runtime, rollback ante fallo; códigos 0/2/1.                                                             |
| T2.2 Bootstrap de un paso             | Hecho  | `mr install --harness … --repo … --verify` enlaza y verifica; `scripts/bootstrap.sh` usa el binario de la release y no requiere Python/`uv`. |
| T2.3 `post-release-smoke` fail-closed | Hecho  | Exit 3 ya no se tolera; layouts mínimos de los 3 harnesses cubiertos por test.                                                               |

### Fase 3 — Enrutador híbrido e invocación automática

| Tarea            | Estado | Evidencia                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------- |
| T3.1 `router.rs` | Hecho  | Intención ES/EN, cláusulas `Not for`, contexto Git/`.machineroom`, abstención `out_of_scope`.         |
| T3.2 MCP y hooks | Hecho  | Tool `route_context`, CLI `mr route --context`, hook `sessionStart` con adaptador `route_context.py`. |

### Fase 4 — Pipelines nativos, promoción y retirada de Python

| Tarea                                 | Estado                                                                                     | Evidencia                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------- | ------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| T4.1 `diagnosticar`/`auditar` nativos | Hecho                                                                                      | `mr plan`/`mr run` ejecutan ambas rutinas sin `MR_CORE=py`; la auditoría escribe `scan.json`/`scan.md` fuera del repo.                                                                                                                                                                                                                                                                                                                                    |
| T4.2 Equivalencia P1 del host         | Hecho                                                                                      | ADR-0024 + `tools/readiness/host_rules.py`; `structure` y `ci-gate` aplican la regla solo al host. Auditoría P1 del host: 0 bloqueos, 1 pendiente no bloqueante (cobertura).                                                                                                                                                                                                                                                                              |
| T4.3 Promoción atómica                | Hecho                                                                                      | `mr promote --repo … [--run UUID] [--apply]`: dry-run por defecto, replay en worktree temporal, digest de staging, `git apply --check` previo y rollback inverso si falla un parche. Evidencia `promotion.json` con `evidence_sha256`.                                                                                                                                                                                                                    |
| T4.4 Retirada de `MR_CORE=py`         | Pendiente (v11.0, [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171)) | **Corrección 2026-12-09:** la retirada no está hecha. `runtime/src/bin/mr.rs` acepta `MR_CORE=py` (`Ok("py") => python(...)`), los wrappers `machineroom`/`machineroom-install` siguen bifurcando a Python por defecto y el README documenta `MR_CORE=py`. Decisión y matriz de paridad en [ADR-0025](../docs/architecture/decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md). La retirada se hará subcomando a subcomando con matriz verde (v11.0). |

## Verificación ejecutada

```bash
cargo test --locked --manifest-path runtime/Cargo.toml   # 54 tests OK (2 ignored de sandbox)
make validate                                            # gate canónico completo OK
PYTHONPATH=tools python -m readiness.cli audit --repo . --offline --out DIR
                                                        # P1 host: 0 bloqueos, 1 pendiente no bloqueante
bash scripts/tests/test_arch_sandbox_vm.sh … pinned      # canary Arch local OK
bash scripts/bootstrap.sh … --harness grok-build …        # bootstrap nativo OK sin Python/uv
mr install --version 10.1.4 --harness all --repo PROJECT --verify
(cd PROJECT && mr doctor --harness all --json)
                                                        # T4.4: instalación y doctor pass
                                                        # contra la release publicada v10.1.4
```

## Bloqueos y riesgos residuales

- El verde del workflow `arch-canary` en `main` solo se confirma tras el
  siguiente nightly o un `workflow_dispatch`; no se dispara sin autorización.
- La superficie Python de desarrollo (installer harness/doctor y fallback de
  checkout) se mantiene para pruebas; las releases no la requieren.
- Issue #108 se cierra cuando el `arch-canary` nocturno esté verde en `main`.
- Los proveedores externos con modelo (Grok Build/Codex/OpenCode) requieren
  credenciales para cobertura real; en CI sin credenciales se valida layout,
  descubrimiento, hooks y protocolo MCP.
