# Ejecución de planes (`mr run PLAN`)

Contrato del ejecutor nativo de planes guardados. `mr run PLAN` no delega en
`tools/operator_cli.py`: lee el plan guardado, valida su digest, prepara árboles de
trabajo aislados, ejecuta las tareas con el adaptador Grok supervisado, escribe
evidencia verificada y actualiza `.machineroom/status.yaml`. El orquestador Python que
quedó en el árbol es herramienta de desarrollo y no forma parte del producto
([ADR-0029](architecture/decisions/ADR-0029-orquestador-python-herramienta-desarrollo.md));
su retirada física está en #207.

`MR_CORE` se retiró en 11.0.0: el ejecutor Python de compatibilidad ya no existe y
definir la variable (cualquier valor) es un error de uso con **2**. El camino nativo
nunca cae a Python en silencio: si no puede completar un plan, imprime
`blocked: <motivo>` y sale con **3** sin escribir estado.

## Despacho

| Forma del plan guardado                                   | Camino                                                                                           |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `routine: preparar` (plan generado por `mr plan`)         | Ejecutor revisado estricto (`native_plan`) que reconstruye el plan desde la intención y el HEAD. |
| Plan explícito con grafo `tasks`                          | Ejecutor nativo de planes explícitos (`native_plan::exec`)                                       |
| Plan sin grafo `tasks` (p. ej. `diagnosticar`, `auditar`) | `blocked` con motivo y salida 3; no hay ejecutor alternativo                                     |
| Cualquier invocación con `MR_CORE` definido               | Error de uso: la variable se retiró en 11.0.0 (salida 2)                                         |

Un plan explícito puede declarar `plan_digest` (64 hex). Cuando está presente debe
coincidir con el SHA-256 del documento `tasks` canónico; si no, el plan se rechaza con
salida 2 y sin efectos. Cuando se omite, el digest se calcula, se guarda en
`status.active_plan.digest`/`status.plan_digest` y se compara en cada reanudación.

## Validación antes de escribir

1. `version: 1`, `repo` absoluto, `intention`, `routine` y `harness` presentes.
2. `tasks.schema_version == 1`, `plan_id` en slug, `base_revision` con 40 hex.
3. Cada tarea: `id` único, `phase` del catálogo, `operation` válida, dependencias
   conocidas y sin ciclos, `read_scope`/`write_scope` relativos sin `..`, `verification`
   no vacía y `on_failure` en `stop|continue-independent`.
4. Digest del documento `tasks` (JSON canónico) frente a `plan_digest`, si existe.
5. `git rev-parse HEAD == base_revision`; si cambió, mensaje
   `el plan guardado o la revisión Git ha cambiado.` y salida 2.
6. Preflight de cada operación y verificación en el registro (`tools/execution/registry.yaml`).
7. Recién entonces: sandbox `init` si falta estado, bloqueo de ejecución
   (`.machineroom/runs/.operator.lock`), plan en `.machineroom/plans/<plan_id>.md`,
   activación y transiciones.

## Ejecución por tarea

- Un `temp_root` (`machineroom-orchestration-*`) por ejecución con un worktree
  `staging` y, por tarea, `<id>-writer` y `<id>.candidate` (detached, sobre
  `base_revision`).
- Los worktrees de escritura reproducen los parches aceptados y los sellan con un
  commit `integrated-base-for-<id>`, de modo que el diff de la tarea solo contiene su
  `write_scope`.
- El adaptador Grok se ejecuta en el worktree de escritura con `--sandbox enabled`,
  entorno restringido, grupo de procesos propio, límite de 300 s y cancelación por
  SIGINT/SIGTERM.
- Se captura un parche binario, se valida su digest contra el manifiesto, se aplica en
  el worktree candidato y se corren las verificaciones nativas.
- El parche verificado se integra en `staging`, se re-verifican los digests y se
  reescribe `integrated.manifest.json` acumulado.
- Solo entonces la tarea pasa a `succeeded` con su recibo (`run_id`, `output_digest`) e
  historia; cualquier fallo deja `failed|blocked|cancelled` con `detail` y sin evidencia
  de éxito.

Artefactos por ejecución en `.machineroom/runs/<workspace_run>/`:
`<task>.patch`, `<task>.manifest.json`, `<task>.policy.json` e
`integrated.manifest.json` (`run_id`, `base_revision`, `order`, `files`, `sha256`,
`staging_digest`). Evidencia en `.machineroom/evidence/<run_id>.json` (esquema
`verified-execution`, `plan_id`, `task_id`, `skill`, `effect`, digests y verificaciones).

Las tareas se ejecutan en orden topológico por olas, de forma secuencial y
determinista (`max_parallel = 1`). Las tareas `succeeded` de una ejecución previa se
re-verifican contra su recibo y su evidencia y se reproducen en `staging` sin volver a
invocar al adaptador.

## Códigos de salida

| Situación                                                               | Salida |
| ----------------------------------------------------------------------- | ------ |
| Plan completo, todo `succeeded`                                         | 0      |
| Uso inválido, plan manipulado, plan ya activo distinto, error operativo | 2      |
| Tarea `blocked`, plan no ejecutable en la ruta nativa (`blocked: ...`)  | 3      |
| Tarea `failed`, cancelación o timeout                                   | 1      |

## Capacidades: Rust vs ejecutor Python

| Pieza                                                                              | Python (`tools/orchestrator` + `operator_cli.py`) | Rust `mr run`                                                   | Estado                           |
| ---------------------------------------------------------------------------------- | ------------------------------------------------- | --------------------------------------------------------------- | -------------------------------- |
| Lectura y esquema del plan                                                         | `contracts.plan` (jsonschema)                     | Validación propia equivalente                                   | Verde                            |
| Reconstrucción anti-manipulación de `preparar`                                     | `saved == plan(...)`                              | `native_plan::Reviewed` (misma regla)                           | Verde                            |
| Digest del documento y binding a `HEAD`                                            | `PlanDocument.digest`                             | SHA-256 canónico + `base_revision == HEAD`                      | Verde                            |
| Scheduler DAG                                                                      | `Scheduler` (hasta 4 en paralelo)                 | Olas topológicas, secuencial                                    | Parcial: sin concurrencia        |
| Transiciones de estado                                                             | `status_bump.*`                                   | `plan_worker::transitions`                                      | Verde                            |
| Worktrees aislados                                                                 | `RunWorkspace`/`WorktreeManager`                  | `plan_worker::worktrees` (staging/writer/candidate/replay/seal) | Verde                            |
| Parches y manifiestos                                                              | `capture_patch` binario                           | `capture` binario con `write_scope` exacto                      | Verde                            |
| Recibos y evidencia                                                                | `execution.evidence`/`verify_and_store`           | `plan_worker::receipts` + `evidence`                            | Verde                            |
| Verificación `proposal-review`                                                     | `orchestrator.verifiers`                          | Nativa (título, `## Alcance`, `## Casos de prueba`)             | Verde                            |
| Verificación `staged-paths`                                                        | `orchestrator.verifiers`                          | Nativa (existe y no vacío)                                      | Verde                            |
| Verificadores pytest/gate con bubblewrap (`pytest-orchestrator`, `gate_result`, …) | `bwrap` + pytest                                  | No                                                              | Blocked: sin verificador nativo  |
| Adaptador Grok                                                                     | `harness.grok`                                    | `native_adapter` supervisado                                    | Verde                            |
| Adaptadores Codex/OpenCode                                                         | No implementados                                  | No                                                              | Blocked: sin adaptador           |
| Rutinas `diagnosticar` / `auditar`                                                 | `run_registered` / script de auditoría            | No                                                              | Blocked: sin generador nativo    |
| Operaciones `mutate-host`/`communicate-external`, con aprobación o snapshot        | `run_registered`                                  | No                                                              | Blocked: ruta nativa restringida |
| Operaciones sin `completion_phases` para la fase de la tarea                       | Rechazo de evidencia                              | Preflight `blocked`                                             | Blocked                          |
| Tareas de solo lectura (`write_scope` vacío)                                       | Candidato + `verify_and_store`                    | No                                                              | Blocked                          |
| Cancelación / timeout                                                              | `cancel_event` + timeout                          | Señales + grupo de procesos + 300 s                             | Verde                            |
| Reanudación idempotente                                                            | `_rebuild_from_succeeded`                         | `resume_task` + replay de parches                               | Verde                            |

## Planes bloqueados en la ruta nativa

Se declaran `blocked` (nunca PASS silencioso) y están cubiertos por
`runtime/tests/plan_exec.rs`; la ruta Python que los cubría salió del producto en 11.0.0
y sus módulos restantes son de desarrollo (ADR-0029):

- Planes de rutina `diagnosticar` y `auditar` (sin grafo de tareas):
  `test routine_plans_that_still_need_the_interpreter_are_blocked_not_delegated`.
- Planes explícitos con operaciones de host/publicación, con aprobación o snapshot, o
  con verificaciones del catálogo Python (pytest, gates, revisiones independientes):
  `test unsupported_operation_blocks_with_reason_and_without_effects`.
- Planes con `harness` distinto de `grok-build` o sin binario `grok` disponible: mismo
  `blocked` con motivo.

## Evidencia automatizada

- `runtime/tests/plan_exec.rs`: plan de dos tareas con `grok` fixture (worktrees,
  parches, manifiesto integrado, dos recibos y evidencias, estado final, reanudación
  idempotente), operación no soportada sin efectos, cancelación con SIGTERM, fallo del
  adaptador, digest/HEAD manipulados y rechazo de `MR_CORE` (exit 2).
- `runtime/src/native_adapter.rs` (unit): timeout de supervisión con grupo de procesos y
  límite de salida por stream.
- `tools/orchestrator/tests/test_operator_flow.py` con `MR_TEST_RUST_BIN`: el plan
  `preparar` generado por `mr plan` conserva el camino estricto, el rechazo de planes
  manipulados y la reanudación sin invocar al adaptador.
