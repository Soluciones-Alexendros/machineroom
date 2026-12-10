# Matriz de paridad `MR_CORE` (v11.0 / M12)

Estado de la coexistencia entre el núcleo Python de referencia y el núcleo Rust
`mr`. La retirada de `MR_CORE=py` ([#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171))
solo avanza con evidencia automatizada. Decisión:
[ADR-0025](decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md).

Leyenda: **Verde** = implementación nativa con test automatizado · **Parcial** =
implementación nativa con límites documentados · **Blocked** = sin paridad o sin
referencia independiente, con motivo · **Retirado** = el camino Python ya no existe.

| Subcomando / ruta                                                                         | Referencia Python                       | Rust (`mr`) | Estado  | Evidencia                                                                                                                              | Notas                                                                                                                                                                                                         |
| ----------------------------------------------------------------------------------------- | --------------------------------------- | ----------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`                                                                                  | Sí (`workspace-router/run.py`)          | Sí          | Verde   | `runtime/tests/parity.rs` (fila status), `runtime/tests/runtime.rs` (`status_*`)                                                       | Compara versión, fase, avance y revisión contra la referencia Python cuando `uv` está disponible. `MR_CORE=py` retirado.                                                                                      |
| `doctor`                                                                                  | Retirado (`doctor.py` delega en `mr`)   | Sí          | Verde   | `runtime/tests/doctor.rs`, `runtime/tests/verify.rs`                                                                                   | Sin referencia Python independiente desde M5; el wrapper histórico solo ejecuta `mr doctor`. `MR_CORE=py` retirado.                                                                                           |
| `validate`                                                                                | No equivalente (`run-validation.sh`)    | Sí          | Verde   | `runtime/tests/install.rs` (`validate_catalog_*`), `runtime/tests/verify.rs`                                                           | Inventario, catálogo e índice con tests propios. La comparación Python se reporta `blocked` en `parity.rs`. `MR_CORE=py` retirado.                                                                            |
| `install`                                                                                 | Sí (`installer_cli.py`)                 | Sí          | Verde   | `runtime/tests/parity.rs` (fila install), `runtime/tests/cli.rs`, `runtime/tests/install.rs`                                           | Compara versión y materialización de skill contra `sync_payload`. `MR_CORE=py` retirado.                                                                                                                      |
| `runtime-sync` / `update`                                                                 | Retirado (`installer_cli.py`)           | Sí          | Verde   | `runtime/tests/update.rs`, `runtime/tests/install.rs`                                                                                  | Delta por digest, migraciones y guard de downgrade. `MR_CORE=py` retirado.                                                                                                                                    |
| `rollback`                                                                                | Retirado (`installer_cli.py`)           | Sí          | Verde   | `runtime/tests/install.rs`, `runtime/tests/runtime.rs` (`rollback_*`)                                                                  | Journal y doble versión. `MR_CORE=py` retirado.                                                                                                                                                               |
| `plan` (generar)                                                                          | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/src/native_plan.rs`, `runtime/tests/grok_adapter.rs`                                                                          | La rutina `preparar` es nativa; otras rutinas conservan el ejecutor Python de compatibilidad.                                                                                                                 |
| `run` (ejecutar plan)                                                                     | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/src/plan_run.rs`, `runtime/src/native_plan.rs`                                                                                | Nativo para planes `preparar` con Grok Build; `MR_CORE=py mr run PLAN` sigue siendo el único consumidor documentado de `MR_CORE`.                                                                             |
| `diagnosticar` / `auditar`                                                                | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/src/plan_run.rs`, `README.md`                                                                                                 | Disponibles por el CLI de compatibilidad; no hay adaptador nativo completo.                                                                                                                                   |
| `init` (sandbox)                                                                          | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/tests/runtime.rs` (`registered_init_*`)                                                                                       | Bubblewrap + Landlock + cgroup; el test completo está `ignored` en hosts sin scope de usuario (`not_run`, no PASS).                                                                                           |
| `schema_write`, `status_board`, `specify`, `plan`, `tasks`, `plan_self_change`            | Sí (`operator_cli.py`)                  | Sí          | Parcial | `runtime/tests/runtime.rs` (`registered_init_stays_in_workspace_across_cli_and_mcp`)                                                   | Materializan un archivo nuevo bajo `.machineroom`; requieren el sandbox de host (`not_run` sin bwrap/Landlock).                                                                                               |
| `promote`                                                                                 | No aplica                               | Sí          | Parcial | `runtime/tests/promote.rs`                                                                                                             | `--apply` solo integra un parche verificado; no publica ni hace merge.                                                                                                                                        |
| `create_snapshot`, `validate_snapshot`, `clean_userspace_caches`, `clean_temp`, `hygiene` | Sí (`clean_routine.py`)                 | Sí          | Verde   | `runtime/tests/operator_host.rs`, `runtime/tests/operator_preflight.rs`                                                                | Aprobación por `MR_OPERATOR_APPROVAL`, snapshot obligatorio cuando el registro lo exige, alcance validado y evidencia revisable con `mr review`.                                                              |
| `publish`                                                                                 | Sí (`operator_cli.py`)                  | Sí          | Verde   | `runtime/tests/operator_host.rs` (`publication_*`)                                                                                     | Destino `owner/repo` y ficheros con digest quedan ligados al `plan_digest`; sin aprobación no ejecuta `gh`.                                                                                                   |
| `clean_package_cache`                                                                     | Sí (`clean_routine.py`)                 | Sí          | Verde   | `runtime/tests/operator_host.rs` (`package_cache_cleanup_requires_approval_snapshot_and_stays_in_scope`)                               | Nativa sobre un directorio de caché declarado y confinado a `MR_HOST_ROOT`; aprobación, snapshot verificado, `dry_run` y evidencia en `.machineroom/evidence/`.                                               |
| `clean_journal`                                                                           | Sí (`clean_routine.py`)                 | Sí          | Verde   | `runtime/tests/operator_host.rs` (`journal_cleanup_keeps_the_newest_file_and_ignores_unrelated_entries`)                               | Vacía `.journal` antiguos dentro del directorio declarado y conserva siempre el más reciente; ignora el resto de ficheros y no sigue symlinks.                                                                |
| `clean_orphans`                                                                           | Sí (`clean_routine.py`)                 | Sí          | Parcial | `runtime/tests/operator_host.rs` (`orphan_cleanup_only_removes_declared_packages_inside_the_fixture_database`)                         | Elimina solo los registros de la lista explícita dentro de una base declarada; la transacción real del gestor de paquetes (`/var/lib/pacman`, `/var/lib/dpkg`, `/var/lib/rpm`) responde `requires_real_host`. |
| `clean_needrestart`                                                                       | Sí (`clean_routine.py`)                 | Sí          | Verde   | `runtime/tests/operator_host.rs` (`needrestart_restarts_only_the_services_in_the_fixture_report`)                                      | Lee un informe declarado, valida los servicios y solo reinicia los listados; el test inyecta un `systemctl` falso por `PATH` y no toca el host real.                                                          |
| `update_firmware`, `restore_snapshot`, `apply_hardening`, `install`                       | Sí (scripts de skill, `local-security`) | No          | Blocked | `runtime/tests/operator_host.rs` (`real_host_operations_stay_blocked_with_a_verifiable_reason`), `runtime/tests/operator_preflight.rs` | Firmware (fwupd), restauración de snapshots del sistema, hardening y transacción de paquetes reescriben el host físico: `blocked` con `requires_real_host`, `executor_available=false` y `not_run` en CI.     |
| `clean_routine` (compuesta)                                                               | Sí (`clean_routine.py`)                 | No          | Blocked | `runtime/tests/operator_host.rs` (`real_host_operations_stay_blocked_with_a_verifiable_reason`)                                        | No es un ejecutor: cada paso nativo se invoca por separado con su propia aprobación, snapshot y evidencia.                                                                                                    |

No quedan filas «?»: cada fila tiene evidencia o un motivo de bloqueo verificable.

## Evidencia de la matriz

- `runtime/tests/parity.rs` compara `status` e `install` contra la referencia Python
  cuando `uv` está disponible; las filas sin referencia independiente se agregan como
  `blocked`/`not_run` y el agregado nunca devuelve `pass`.
- `runtime/tests/operator_host.rs` prueba aprobación, snapshot obligatorio, rechazo de
  alcance y evidencia verificable con `mr review` para operaciones nativas de host,
  incluidas `clean_package_cache`, `clean_journal`, `clean_orphans` y `clean_needrestart`
  sobre fixtures inyectados con `MR_HOST_ROOT`, y el bloqueo con motivo de las operaciones
  que exigen host real.
- `runtime/tests/operator_preflight.rs` fija el contrato de `mr plan-operation` (exit 3,
  requisitos, `executor_available` y motivo explícito para lo bloqueado).
- `runtime/tests/cli.rs` cubre la retirada de `MR_CORE=py` en el dispatcher y los shims.
- El pipeline `runtime-rust` ejecuta `cargo test --locked --all-targets`; por tanto
  `parity.rs` y `operator_host.rs` forman parte del gate.

## Estado de retirada de `MR_CORE`

| Consumidor                                                            | Estado   | Detalle                                                                                                                                                              |
| --------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `status`, `doctor`, `validate`, `install`, `runtime-sync`, `rollback` | Retirado | `runtime/src/bin/mr.rs` ya no tiene `python()` ni la rama `Ok("py") => python(...)`. `MR_CORE=py` falla con mensaje de retirada y exit 2.                            |
| `mr run PLAN`                                                         | Vigente  | `runtime/src/plan_run.rs` usa `MR_CORE=py` para seleccionar el ejecutor de compatibilidad del plan. Se retira al cerrar la paridad de `run` en una release completa. |
| Wrappers `machineroom` / `machineroom-install`                        | Retirado | Delegación directa al binario `mr`; no consultan `MR_CORE`.                                                                                                          |
| `packaging/arch/doctor.sh`                                            | Retirado | Ya no exporta `MR_CORE=rs`.                                                                                                                                          |

## Checklist de cierre #171 (pendiente de release y autorización)

- [x] Retirar `MR_CORE=py` de `status`, `doctor`, `validate`, `install`, `runtime-sync` y
      `rollback` con evidencia en `runtime/tests/parity.rs` y los tests nativos.
- [x] Eliminar `python()` y el fallback `MR_SOURCE` asociado del dispatcher.
- [x] Actualizar `README.md`, `machineroom`, `machineroom-install` y
      `packaging/arch/doctor.sh`.
- [x] Publicar operaciones de host nativas con aprobación, snapshot, alcance y evidencia.
- [x] Clasificar las host-ops restantes: cuatro nativas sobre fixtures inyectados y cinco
      `requires_real_host` con motivo verificable (M14).
- [ ] Verde en una release completa con la matriz sin filas `blocked` de referencia.
- [ ] Retirar `MR_CORE=py` de `mr run PLAN`.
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
