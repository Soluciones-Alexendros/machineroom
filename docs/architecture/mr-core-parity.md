# Matriz de paridad `MR_CORE` (v10.2)

Estado de la coexistencia entre el núcleo Python de referencia y el núcleo Rust
`mr`. La retirada de `MR_CORE=py` ([#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171))
solo avanza cuando la fila correspondiente es verde en CI durante una release
completa. Decisión: [ADR-0025](decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md).

Leyenda: **Sí** = implementado y verificado · **Parcial** = implementado con
restricciones documentadas · **No** = no disponible · **?** = sin evidencia
automatizada en este momento (no se asume paridad).

| Subcomando / ruta                      | Python (`MR_CORE=py`) | Rust (`mr`) | Paridad   | Notas                                                                                                    |
| -------------------------------------- | --------------------- | ----------- | --------- | -------------------------------------------------------------------------------------------------------- |
| `plan` (preparar)                      | Sí                    | Sí          | Parcial   | Rust sin Python ni `uv`; rutas de compatibilidad pendientes.                                             |
| `run` (ejecutar plan)                  | Sí                    | Sí          | Parcial   | Requiere Git y Grok Build.                                                                               |
| `diagnosticar` / `auditar`             | Sí                    | Sí          | Parcial   | README: disponibles en el CLI de compatibilidad.                                                         |
| `init` (sandbox)                       | Sí                    | Sí          | Parcial   | Bubblewrap + Landlock + cgroup.                                                                          |
| `schema_write`, `status_board`         | Sí                    | Sí          | ?         | Perfiles de sandbox con `--allow-workspace`.                                                             |
| `specify`, `tasks`, `plan_self_change` | Sí                    | Sí          | ?         | Ídem.                                                                                                    |
| `install` (runtime)                    | Sí                    | Sí          | Parcial   | Rust verifica checksum/atestación; M3.                                                                   |
| `runtime-update` / `rollback`          | Sí                    | Sí          | Parcial   | Rollback nativo con journal (M4).                                                                        |
| `doctor`                               | Sí                    | Sí          | Parcial   | Salida JSON por arnés.                                                                                   |
| `validate`                             | Sí                    | Sí          | Parcial   | `--check-index`, `--release`, `--development`.                                                           |
| `promote`                              | No aplica             | Parcial     | Pendiente | README: promoción bloqueada en el núcleo nativo; plan T4.3 la declara hecha. Verificar antes de retirar. |
| Operaciones de host / publicación      | Sí                    | No          | Pendiente | README: bloqueadas en el núcleo nativo.                                                                  |
| `status`                               | Sí                    | Sí          | ?         | Lee `.machineroom/status.yaml` (estado local).                                                           |

## Regla de retirada

1. Añadir a esta tabla la fila del subcomando con su evidencia (test/CI).
2. Verde en CI durante una release completa.
3. Eliminar el `match` de `MR_CORE` para ese subcomando y su rama Python.
4. Repetir hasta que no quede ninguna fila `py`; entonces cerrar #171 y marcar
   ADR-0025 como Superseded.

No se admite retirar `MR_CORE` de golpe: los wrappers `machineroom` y
`machineroom-install` lo consultan antes de despachar.
