# Matriz de paridad `MR_CORE` (v11.0 / M12)

Estado de la coexistencia entre el núcleo Python de referencia y el núcleo Rust
`mr`. La retirada de `MR_CORE=py` ([#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171))
solo avanza con evidencia automatizada. Decisión:
[ADR-0025](decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md).

Leyenda: **Verde** = implementación nativa con test automatizado · **Parcial** =
implementación nativa con límites documentados · **Blocked** = sin paridad o sin
referencia independiente, con motivo · **Retirado** = el camino Python ya no existe.

| Subcomando / ruta                                                                                                                                                                | Referencia Python                     | Rust (`mr`) | Estado  | Evidencia                                                                                    | Notas                                                                                                                                                                                                                                                           |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | ----------- | ------- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`                                                                                                                                                                         | Sí (`workspace-router/run.py`)        | Sí          | Verde   | `runtime/tests/parity.rs` (fila status), `runtime/tests/runtime.rs` (`status_*`)             | Compara versión, fase, avance y revisión contra la referencia Python cuando `uv` está disponible. `MR_CORE=py` retirado.                                                                                                                                        |
| `doctor`                                                                                                                                                                         | Retirado (`doctor.py` delega en `mr`) | Sí          | Verde   | `runtime/tests/doctor.rs`, `runtime/tests/verify.rs`                                         | Sin referencia Python independiente desde M5; el wrapper histórico solo ejecuta `mr doctor`. `MR_CORE=py` retirado.                                                                                                                                             |
| `validate`                                                                                                                                                                       | No equivalente (`run-validation.sh`)  | Sí          | Verde   | `runtime/tests/install.rs` (`validate_catalog_*`), `runtime/tests/verify.rs`                 | Inventario, catálogo e índice con tests propios. La comparación Python se reporta `blocked` en `parity.rs`. `MR_CORE=py` retirado.                                                                                                                              |
| `install`                                                                                                                                                                        | Sí (`installer_cli.py`)               | Sí          | Verde   | `runtime/tests/parity.rs` (fila install), `runtime/tests/cli.rs`, `runtime/tests/install.rs` | Compara versión y materialización de skill contra `sync_payload`. `MR_CORE=py` retirado.                                                                                                                                                                        |
| `runtime-sync` / `update`                                                                                                                                                        | Retirado (`installer_cli.py`)         | Sí          | Verde   | `runtime/tests/update.rs`, `runtime/tests/install.rs`                                        | Delta por digest, migraciones y guard de downgrade. `MR_CORE=py` retirado.                                                                                                                                                                                      |
| `rollback`                                                                                                                                                                       | Retirado (`installer_cli.py`)         | Sí          | Verde   | `runtime/tests/install.rs`, `runtime/tests/runtime.rs` (`rollback_*`)                        | Journal y doble versión. `MR_CORE=py` retirado.                                                                                                                                                                                                                 |
| `plan` (generar)                                                                                                                                                                 | Sí (`operator_cli.py`)                | Sí          | Parcial | `runtime/src/native_plan.rs`, `runtime/tests/grok_adapter.rs`                                | La rutina `preparar` es nativa; otras rutinas conservan el ejecutor Python de compatibilidad.                                                                                                                                                                   |
| `run` (ejecutar plan)                                                                                                                                                            | Sí (`operator_cli.py`)                | Sí          | Parcial | `runtime/tests/plan_exec.rs`, `runtime/src/native_plan/exec.rs`                              | Nativo por defecto: plan `preparar` revisado y planes explícitos con grafo de tareas, worktrees, recibos, evidencia y reanudación (`docs/plan-execution.md`). Lo no portable sale `blocked` con exit 3; `MR_CORE=py mr run PLAN` queda como escape documentado. |
| `diagnosticar` / `auditar`                                                                                                                                                       | Sí (`operator_cli.py`)                | No          | Blocked | `runtime/tests/plan_exec.rs`                                                                 | Sin grafo de tareas: `mr run` devuelve `blocked` con motivo y exit 3; requieren `MR_CORE=py`.                                                                                                                                                                   |
| `init` (sandbox)                                                                                                                                                                 | Sí (`operator_cli.py`)                | Sí          | Parcial | `runtime/tests/runtime.rs` (`registered_init_*`)                                             | Bubblewrap + Landlock + cgroup; el test completo está `ignored` en hosts sin scope de usuario (`not_run`, no PASS).                                                                                                                                             |
| `schema_write`, `status_board`, `specify`, `plan`, `tasks`, `plan_self_change`                                                                                                   | Sí (`operator_cli.py`)                | Sí          | Parcial | `runtime/tests/runtime.rs` (`registered_init_stays_in_workspace_across_cli_and_mcp`)         | Materializan un archivo nuevo bajo `.machineroom`; requieren el sandbox de host (`not_run` sin bwrap/Landlock).                                                                                                                                                 |
| `promote`                                                                                                                                                                        | No aplica                             | Sí          | Parcial | `runtime/tests/promote.rs`                                                                   | `--apply` solo integra un parche verificado; no publica ni hace merge.                                                                                                                                                                                          |
| `create_snapshot`, `validate_snapshot`, `clean_userspace_caches`, `clean_temp`, `hygiene`                                                                                        | Sí (`clean_routine.py`)               | Sí          | Verde   | `runtime/tests/operator_host.rs`, `runtime/tests/operator_preflight.rs`                      | Aprobación por `MR_OPERATOR_APPROVAL`, snapshot obligatorio cuando el registro lo exige, alcance validado y evidencia revisable con `mr review`.                                                                                                                |
| `publish`                                                                                                                                                                        | Sí (`operator_cli.py`)                | Sí          | Verde   | `runtime/tests/operator_host.rs` (`publication_*`)                                           | Destino `owner/repo` y ficheros con digest quedan ligados al `plan_digest`; sin aprobación no ejecuta `gh`.                                                                                                                                                     |
| Resto de operaciones de host (`clean_package_cache`, `clean_journal`, `clean_orphans`, `clean_needrestart`, `update_firmware`, `restore_snapshot`, `apply_hardening`, `install`) | Sí (scripts de skill)                 | No          | Blocked | `runtime/tests/operator_preflight.rs`, `runtime/tests/parity.rs`                             | Requieren gestor de paquetes, journal, firmware o cambios de seguridad sobre el host; `mr run` devuelve bloqueo con motivo y `executor_available=false`. Pendiente de #171 (riesgo de escisión del plan M12).                                                   |

No quedan filas «?»: cada fila tiene evidencia o un motivo de bloqueo verificable.

## Evidencia de la matriz

- `runtime/tests/parity.rs` compara `status` e `install` contra la referencia Python
  cuando `uv` está disponible; las filas sin referencia independiente se agregan como
  `blocked`/`not_run` y el agregado nunca devuelve `pass`.
- `runtime/tests/operator_host.rs` prueba aprobación, snapshot obligatorio, rechazo de
  alcance y evidencia verificable con `mr review` para operaciones nativas de host.
- `runtime/tests/operator_preflight.rs` fija el contrato de `mr plan-operation` (exit 3,
  requisitos y `executor_available`).
- `runtime/tests/cli.rs` cubre la retirada de `MR_CORE=py` en el dispatcher y los shims.
- `runtime/tests/plan_exec.rs` cubre el ejecutor nativo de planes: plan de dos tareas
  con `grok` fixture, worktrees, parches, recibos, evidencia, estado final, reanudación,
  operación no soportada, cancelación, fallo del adaptador y digest/HEAD manipulados.
- El pipeline `runtime-rust` ejecuta `cargo test --locked --all-targets`; por tanto
  `parity.rs`, `operator_host.rs` y `plan_exec.rs` forman parte del gate.

## Estado de retirada de `MR_CORE`

| Consumidor                                                            | Estado   | Detalle                                                                                                                                                                                                                                                             |
| --------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`, `doctor`, `validate`, `install`, `runtime-sync`, `rollback` | Retirado | `runtime/src/bin/mr.rs` ya no tiene `python()` ni la rama `Ok("py") => python(...)`. `MR_CORE=py` falla con mensaje de retirada y exit 2.                                                                                                                           |
| `mr run PLAN`                                                         | Escape   | `runtime/src/plan_run.rs`: nativo por defecto; `MR_CORE=py` selecciona el ejecutor de compatibilidad solo para planes no portables (rutinas `diagnosticar`/`auditar`, host-ops, verificadores Python). Se retira al declarar paridad plena en una release completa. |
| Wrappers `machineroom` / `machineroom-install`                        | Retirado | Delegación directa al binario `mr`; no consultan `MR_CORE`.                                                                                                                                                                                                         |
| `packaging/arch/doctor.sh`                                            | Retirado | Ya no exporta `MR_CORE=rs`.                                                                                                                                                                                                                                         |

## Checklist de cierre #171 (pendiente de release y autorización)

- [x] Retirar `MR_CORE=py` de `status`, `doctor`, `validate`, `install`, `runtime-sync` y
      `rollback` con evidencia en `runtime/tests/parity.rs` y los tests nativos.
- [x] Eliminar `python()` y el fallback `MR_SOURCE` asociado del dispatcher.
- [x] Actualizar `README.md`, `machineroom`, `machineroom-install` y
      `packaging/arch/doctor.sh`.
- [x] Publicar operaciones de host nativas con aprobación, snapshot, alcance y evidencia.
- [x] `mr run PLAN` nativo por defecto para planes `preparar` y planes explícitos
      portables, con `blocked` explícito (exit 3) y escape `MR_CORE=py`
      (`runtime/tests/plan_exec.rs`, `docs/plan-execution.md`).
- [ ] Verde en una release completa con la matriz sin filas `blocked` de referencia.
- [ ] Retirar el escape `MR_CORE=py` de `mr run PLAN` cuando las rutinas
      `diagnosticar`/`auditar`, las host-ops y los verificadores Python tengan paridad
      nativa.
- [ ] Cerrar #171 y marcar ADR-0025 como **Superseded** (requiere autorización del
      operador; no se ejecuta en este PR).

## Regla de retirada

1. Añadir a esta tabla la fila del subcomando con su evidencia (test/CI).
2. Verde en CI durante una release completa.
3. Eliminar el `match` de `MR_CORE` para ese subcomando y su rama Python.
4. Repetir hasta que no quede ninguna fila `py`; entonces cerrar #171 y marcar
   ADR-0025 como Superseded.

Las filas sin referencia independiente se marcan `blocked`/`not_run` con motivo; nunca
se promocionan a verde.
