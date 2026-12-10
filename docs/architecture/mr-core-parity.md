# Matriz de paridad `MR_CORE` (v11.0.0, retirada completa)

Estado de la coexistencia entre el núcleo Python de referencia y el núcleo Rust
`mr`. La retirada de `MR_CORE=py` ([#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171))
se completó en 11.0.0 con evidencia automatizada. Decisión:
[ADR-0025](decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md) (Superseded).

Leyenda: **Verde** = implementación nativa con test automatizado · **Parcial** =
implementación nativa con límites documentados · **Blocked** = sin paridad o sin
referencia independiente, con motivo · **Retirado** = el camino Python ya no existe.

| Subcomando / ruta                                                                         | Referencia Python                       | Rust (`mr`) | Estado  | Evidencia                                                                                                                                                                                                            | Notas                                                                                                                                                                                                                                                                               |
| ----------------------------------------------------------------------------------------- | --------------------------------------- | ----------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`                                                                                  | Sí (`workspace-router/run.py`)          | Sí          | Verde   | `parity.rs::parity_matrix_compares_available_python_references_and_reports_blocked_rows`, `runtime.rs::status_preserves_existing_state_and_defaults`                                                                 | Compara versión, fase, avance y revisión contra la referencia Python cuando `uv` está disponible. `MR_CORE=py` retirado.                                                                                                                                                            |
| `doctor`                                                                                  | Retirado (`doctor.py` delega en `mr`)   | Sí          | Verde   | `doctor.rs::healthy_install_passes_and_freezes_the_report_schema`, `doctor.rs::corrupt_digest_fails_and_names_the_deviation`                                                                                         | Sin referencia Python independiente desde M5; el wrapper histórico solo ejecuta `mr doctor`. `MR_CORE=py` retirado.                                                                                                                                                                 |
| `validate`                                                                                | No equivalente (`run-validation.sh`)    | Sí          | Verde   | `install.rs::validate_catalog_reports_drift_without_rewriting_in_check_mode`, `install.rs::validate_catalog_reports_registry_drift_without_rewriting_it`                                                             | Inventario, catálogo e índice con tests propios. La comparación Python se reporta `blocked` en `parity.rs`. `MR_CORE=py` retirado.                                                                                                                                                  |
| `install`                                                                                 | Sí (`installer_cli.py`)                 | Sí          | Verde   | `parity.rs::parity_matrix_...`, `cli.rs::install_materializes_harness_packages_and_reports_json`, `install.rs::install_dry_run_repeat_upgrade_rollback_and_reject_drift_without_python`                              | Compara versión y materialización de skill contra `sync_payload`. `MR_CORE=py` retirado.                                                                                                                                                                                            |
| `runtime-sync` / `update`                                                                 | Retirado (`installer_cli.py`)           | Sí          | Verde   | `update.rs::check_reports_the_delta_without_writing_or_creating_slots`, `cli.rs::update_check_resolves_the_release_without_writing_the_runtime`                                                                      | Delta por digest, migraciones y guard de downgrade. `MR_CORE=py` retirado.                                                                                                                                                                                                          |
| `rollback`                                                                                | Retirado (`installer_cli.py`)           | Sí          | Verde   | `runtime.rs::rollback_switches_the_active_tree_and_keeps_absolute_harness_links`, `runtime.rs::rollback_recovers_an_interrupted_activation_and_refuses_corrupt_candidates`                                           | Journal y doble versión. `MR_CORE=py` retirado.                                                                                                                                                                                                                                     |
| `plan` (generar)                                                                          | Sí (`operator_cli.py`)                  | Sí          | Parcial | `tools/orchestrator/tests/test_operator_flow.py` (lane `MR_TEST_RUST_BIN`), `runtime/src/native_plan.rs`                                                                                                             | La rutina `preparar` es nativa; `diagnosticar` y `auditar` no tienen generador nativo.                                                                                                                                                                                              |
| `run` (ejecutar plan)                                                                     | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/tests/plan_exec.rs`, `runtime/src/native_plan/exec.rs`, `tools/orchestrator/tests/test_operator_flow.py` (lane `MR_TEST_RUST_BIN`)                                                                          | Nativo por defecto: plan `preparar` revisado y planes explícitos con grafo de tareas, worktrees, recibos, evidencia y reanudación (`docs/plan-execution.md`). Lo no portable sale `blocked` con exit 3. `MR_CORE=py mr run PLAN` se retiró en 11.0.0 (definir `MR_CORE` es exit 2). |
| `diagnosticar` / `auditar`                                                                | Sí (`operator_cli.py`)                  | No          | Blocked | `runtime/tests/plan_exec.rs`                                                                                                                                                                                         | Sin grafo de tareas: `mr run` devuelve `blocked` con motivo y exit 3; el ejecutor Python que las cubría se retiró en 11.0.0.                                                                                                                                                        |
| `init` (sandbox)                                                                          | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime.rs::registered_init_fails_closed_without_a_user_scope`, `runtime.rs::registered_init_stays_in_workspace_across_cli_and_mcp`                                                                                 | Bubblewrap + Landlock + cgroup; el test completo está `ignored` en hosts sin scope de usuario (`not_run`, no PASS).                                                                                                                                                                 |
| `schema_write`, `status_board`, `specify`, `plan`, `tasks`, `plan_self_change`            | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/tests/runtime.rs::registered_init_stays_in_workspace_across_cli_and_mcp`                                                                                                                                    | Materializan un archivo nuevo bajo `.machineroom`; requieren el sandbox de host (`not_run` sin bwrap/Landlock).                                                                                                                                                                     |
| `promote`                                                                                 | No aplica                               | Sí          | Parcial | `promote.rs::promote_dry_run_and_apply_are_atomic`, `promote.rs::promote_rejects_a_tampered_patch_without_touching_the_tree`                                                                                         | `--apply` solo integra un parche verificado; no publica ni hace merge.                                                                                                                                                                                                              |
| `create_snapshot`, `validate_snapshot`, `clean_userspace_caches`, `clean_temp`, `hygiene` | Sí (`clean_routine.py`)                 | Sí          | Verde   | `operator_host.rs::host_operation_requires_approval_and_leaves_reviewable_evidence`, `operator_host.rs::snapshot_is_required_before_a_host_mutation`, `operator_host.rs::scope_escape_is_rejected_before_any_effect` | Aprobación por `MR_OPERATOR_APPROVAL`, snapshot obligatorio cuando el registro lo exige, alcance validado y evidencia revisable con `mr review`.                                                                                                                                    |
| `publish`                                                                                 | Sí (`operator_cli.py`)                  | Sí          | Verde   | `operator_host.rs::publication_binds_files_and_destination_to_the_approved_plan`                                                                                                                                     | Destino `owner/repo` y ficheros con digest quedan ligados al `plan_digest`; sin aprobación no ejecuta `gh`.                                                                                                                                                                         |
| `clean_package_cache`                                                                     | Sí (`clean_routine.py`)                 | Sí          | Verde   | `operator_host.rs::package_cache_cleanup_requires_approval_snapshot_and_stays_in_scope`                                                                                                                              | Nativa sobre un directorio de caché declarado y confinado a `MR_HOST_ROOT`; aprobación, snapshot verificado, `dry_run` y evidencia en `.machineroom/evidence/`.                                                                                                                     |
| `clean_journal`                                                                           | Sí (`clean_routine.py`)                 | Sí          | Verde   | `operator_host.rs::journal_cleanup_keeps_the_newest_file_and_ignores_unrelated_entries`                                                                                                                              | Vacía `.journal` antiguos dentro del directorio declarado y conserva siempre el más reciente; ignora el resto de ficheros y no sigue symlinks.                                                                                                                                      |
| `clean_orphans`                                                                           | Sí (`clean_routine.py`)                 | Sí          | Parcial | `operator_host.rs::orphan_cleanup_only_removes_declared_packages_inside_the_fixture_database`                                                                                                                        | Elimina solo los registros de la lista explícita dentro de una base declarada; la transacción real del gestor de paquetes (`/var/lib/pacman`, `/var/lib/dpkg`, `/var/lib/rpm`) responde `requires_real_host`.                                                                       |
| `clean_needrestart`                                                                       | Sí (`clean_routine.py`)                 | Sí          | Verde   | `operator_host.rs::needrestart_restarts_only_the_services_in_the_fixture_report`                                                                                                                                     | Lee un informe declarado, valida los servicios y solo reinicia los listados; el test inyecta un `systemctl` falso por `PATH` y no toca el host real.                                                                                                                                |
| `update_firmware`, `restore_snapshot`, `apply_hardening`, `install`                       | Sí (scripts de skill, `local-security`) | No          | Blocked | `operator_host.rs::real_host_operations_stay_blocked_with_a_verifiable_reason`, `operator_preflight.rs::exposed_native_handlers_and_real_host_blocks_are_explicit`                                                   | Firmware (fwupd), restauración de snapshots del sistema, hardening y transacción de paquetes reescriben el host físico: `blocked` con `requires_real_host`, `executor_available=false` y `not_run` en CI.                                                                           |
| `clean_routine` (compuesta)                                                               | Sí (`clean_routine.py`)                 | No          | Blocked | `operator_host.rs::real_host_operations_stay_blocked_with_a_verifiable_reason`                                                                                                                                       | No es un ejecutor: cada paso nativo se invoca por separado con su propia aprobación, snapshot y evidencia.                                                                                                                                                                          |

No quedan filas «?»: cada fila tiene evidencia o un motivo de bloqueo verificable.

## Evidencia de la matriz

Cada fila enlaza una prueba concreta; ninguna se apoya en una descripción.

- `runtime/tests/parity.rs::parity_matrix_compares_available_python_references_and_reports_blocked_rows`
  compara `status` e `install` contra la referencia Python cuando `uv` está disponible y
  publica las filas sin referencia (doctor, validate, runtime-sync, rollback, host-ops)
  como `blocked` con motivo; el agregado nunca devuelve `pass` mientras queden filas
  bloqueadas.
- `runtime/tests/operator_host.rs` prueba aprobación, snapshot obligatorio, rechazo de
  alcance y evidencia verificable con `mr review` para operaciones nativas de host,
  incluidas `clean_package_cache`, `clean_journal`, `clean_orphans` y `clean_needrestart`
  sobre fixtures inyectados con `MR_HOST_ROOT`, y el bloqueo con motivo de las operaciones
  que exigen host real. `operator_preflight.rs` fija el contrato de `mr plan-operation`
  (exit 3, requisitos, `executor_available` y motivo explícito para lo bloqueado).
- `runtime/tests/cli.rs::retired_mr_core_fails_without_running_python` y
  `cli.rs::deprecated_shims_strict_mode_exits_two_with_the_new_command` cubren la retirada
  de `MR_CORE=py` en el dispatcher y el ciclo de vida de los shims.
- `tools/orchestrator/tests/test_operator_flow.py` cubre `plan` y `run` con el binario real
  cuando `MR_TEST_RUST_BIN` apunta a `mr`; es la lane que ejecuta `ci-gate` en el job
  `runtime-rust`.
- `runtime/tests/plan_exec.rs` cubre el ejecutor nativo de planes: plan de dos tareas
  con `grok` fixture, worktrees, parches, recibos, evidencia, estado final, reanudación,
  operación no soportada, cancelación, fallo del adaptador, digest/HEAD manipulados y el
  rechazo de `MR_CORE` (exit 2).
- El job `runtime-rust` de `ci-gate` ejecuta `cargo test --locked` (target
  `x86_64-unknown-linux-musl`), que incluye todas las pruebas de integración de
  `runtime/tests/`, y una pasada `--ignored` acotada a
  `mcp_rejects_connected_peer_with_different_uid`. Por tanto `parity.rs`,
  `operator_host.rs`, `operator_preflight.rs`, `repair.rs` y `harness_install.rs` forman
  parte del gate.

## Estado de retirada de `MR_CORE`

| Consumidor                                                            | Estado   | Detalle                                                                                                                                                                            |
| --------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`, `doctor`, `validate`, `install`, `runtime-sync`, `rollback` | Retirado | `runtime/src/bin/mr.rs` ya no tiene `python()` ni la rama `Ok("py") => python(...)`. `MR_CORE=py` falla con mensaje de retirada y exit 2.                                          |
| `mr run PLAN`                                                         | Retirado | `runtime/src/plan_run.rs` ejecuta siempre el núcleo Rust; se eliminó la delegación en el ejecutor Python y su resolución de bundle/`MR_SOURCE`. Exit 2 si `MR_CORE` está definido. |
| Wrappers `machineroom` / `machineroom-install`                        | Retirado | Delegación directa al binario `mr`; no consultan `MR_CORE`.                                                                                                                        |
| `packaging/arch/doctor.sh`                                            | Retirado | Ya no exporta `MR_CORE=rs`.                                                                                                                                                        |
| Lane Python de compatibilidad (`tools/`)                              | Retirado | `tools/execution/ops.py` ya no selecciona un ejecutor nativo por entorno y `tools/plan_runtime.py` solo consulta `MR_PLAN_CORE`; ningún camino lee `MR_CORE`.                      |

## Checklist de cierre #171 (completado en 11.0.0)

- [x] Retirar `MR_CORE=py` de `status`, `doctor`, `validate`, `install`, `runtime-sync` y
      `rollback` con evidencia en `runtime/tests/parity.rs` y los tests nativos.
- [x] Eliminar `python()` y el fallback `MR_SOURCE` asociado del dispatcher.
- [x] Actualizar `README.md`, `machineroom`, `machineroom-install` y
      `packaging/arch/doctor.sh`.
- [x] Publicar operaciones de host nativas con aprobación, snapshot, alcance y evidencia.
- [x] Clasificar las host-ops restantes: cuatro nativas sobre fixtures inyectados y cinco
      `requires_real_host` con motivo verificable (M14).
- [x] `mr run PLAN` nativo para planes `preparar` y planes explícitos portables, con
      `blocked` explícito (exit 3) (`runtime/tests/plan_exec.rs`, `docs/plan-execution.md`,
      PR [#196](https://github.com/Soluciones-Alexendros/machineroom/pull/196)).
- [x] Verde en una release completa con la matriz sin filas `py`
      (`ci-gate` de [#194](https://github.com/Soluciones-Alexendros/machineroom/pull/194)
      y de esta release).
- [x] Retirar `MR_CORE` de `mr run PLAN` y de cualquier lectura fuera del guard de
      rechazo (`runtime/tests/plan_exec.rs::reviewed_preparar_plan_keeps_its_reconstruction_check_and_mr_core_is_rejected`).
- [x] Cerrar #171 y marcar ADR-0025 como **Superseded** en la release 11.0.0.

## Regla de retirada

1. Añadir a esta tabla la fila del subcomando con su evidencia (test/CI).
2. Verde en CI durante una release completa.
3. Eliminar el `match` de `MR_CORE` para ese subcomando y su rama Python.
4. Repetir hasta que no quede ninguna fila `py`; entonces cerrar #171 y marcar
   ADR-0025 como Superseded.

Las filas sin referencia independiente se marcan `blocked`/`not_run` con motivo; nunca
se promocionan a verde.
