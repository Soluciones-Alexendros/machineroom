# Plan: tests unitarios de todo el producto

Encargo del operador (2026-12-21): «Plan completo de tests unitarios para todo el producto
garantizando que cada ruta y función es usada y arroja resultados correctos».

Este documento es solo el plan. La implementación de los tests empieza cuando el operador lo
apruebe, fase a fase, cada una en su propio PR.

## 1. Qué significa «cubierto» en este plan

Una función o ruta cuenta como cubierta solo si se cumplen las tres condiciones:

1. **Se ejecuta**: aparece como ejecutada en el informe de cobertura del lenguaje (función y
   líneas), medido con el comando de la sección 7 en esta sesión, no estimado.
2. **Se comprueba su resultado**: al menos un test afirma su salida o su efecto observable
   (valor devuelto, fichero escrito, código de salida, JSON emitido, error con su mensaje). Un
   test que solo la llama sin afirmar nada no cuenta.
3. **Se comprueban sus ramas de fallo**: entrada vacía, límite, inválida, permiso denegado,
   dependencia ausente y conflicto, cuando la función las tiene. Una dependencia ausente se
   afirma como `blocked` / `not_run`, nunca como PASS.

La cobertura es la herramienta para encontrar lo no probado, no el objetivo. La calidad de las
aserciones se vigila aparte con pruebas de mutación en los módulos críticos (fase F6).

Nivel: «unitario» incluye aquí los tests en proceso (pytest con `tmp_path`, `cargo test` con
`tempfile`, `node --test`) y los tests de integración del crate `runtime/tests/*.rs` que llaman
al binario `mr` con un `HOME` y un runtime falsos. Las pruebas de extremo a extremo con agentes
reales (`scripts/tests/test_*_native.sh`, `scripts/test-omarchy.sh`) quedan fuera: ya tienen su
plan en `tasks/plan-pruebas-omarchy.md`.

## 2. Línea base medida (2026-12-21, `main` en `6f77b3c`, v12.9.1)

### 2.1 Python (`tools/`, `skills/*/scripts/`)

Comando: `pytest tools/ skills/ --cov=tools --cov=skills --cov-branch` (sección 7).
Resultado: **919 tests, 919 pass**. Cifras sin contar los propios ficheros de test:

| Paquete                    | Ficheros |    Líneas |     Ramas |
| -------------------------- | -------: | --------: | --------: |
| `tools/readiness`          |       38 |     83,3% |     69,7% |
| `tools/skill-index`        |        2 |     81,2% |     64,7% |
| `tools/agents`             |        1 |     82,1% |     62,5% |
| `skills/web-compliance`    |        4 |     80,9% |     71,8% |
| `skills/local-security`    |        5 |     80,7% |     56,0% |
| `skills/project-status`    |        2 |     77,8% |     66,5% |
| `tools/execution`          |        7 |     74,0% |     62,7% |
| `tools/validate`           |       14 |     72,4% |     62,4% |
| `skills/local-maintenance` |       10 |     71,2% |     50,6% |
| `tools/workspace-router`   |        7 |     67,2% |     50,9% |
| `tools/contracts`          |        7 |     65,7% |     52,5% |
| `tools/skill-router`       |        1 |     64,5% |     50,0% |
| `tools/harness`            |       11 |     58,8% |     52,4% |
| `tools/version`            |        2 |     54,0% |     42,8% |
| Sueltos (`tools/*.py`)     |        8 |      ~75% |      ~55% |
| **Total**                  |      120 | **73,4%** | **59,6%** |

Funciones: **1.117**, de las que **189 no se ejecutan nunca** (17%). Las peores:

| Fichero                                             | Líneas |    Funciones sin ejecutar |
| --------------------------------------------------- | -----: | ------------------------: |
| `tools/workspace-router/run.py`                     |  26,0% |   17 (todos los `_cmd_*`) |
| `tools/harness/activation.py`                       |   0,0% |        12 (módulo entero) |
| `tools/harness/base.py`                             |   0,0% |         4 (módulo entero) |
| `tools/contracts/validate_contracts.py`             |   0,0% |   4 (solo por subproceso) |
| `tools/readiness/staging/offline.py`                |   0,0% | 2 (lo usa la CI reusable) |
| `tools/plan_runtime.py`                             |  25,5% |                         3 |
| `tools/harness/subprocess_run.py`                   |  33,3% |                         3 |
| `tools/version/cut_tag.py`                          |  45,9% |                         9 |
| `tools/execution/registry.py`                       |  53,6% |                         9 |
| `skills/local-maintenance/scripts/clean_routine.py` |  52,9% |                         9 |
| `skills/local-maintenance/scripts/common.py`        |  61,6% |                        15 |
| `tools/version/bump.py`                             |  55,8% |                         6 |
| `tools/validate/hygiene.py`                         |  55,0% |                1 (`main`) |
| `tools/validate/skill_spec.py`                      |  60,9% |                         2 |

Unas 20 de esas 189 son `main()` de validadores que `run-validation.sh` y algunos tests
llaman como subproceso: se ejecutan, pero la medición actual no lo ve (hallazgo H3).

### 2.2 Rust: runtime `mr` / `mr-mcp` (`runtime/`)

Comando: `cargo llvm-cov --no-report --no-fail-fast` y `cargo llvm-cov report` (sección 7).
Resultado bajo cobertura: **202 tests, 198 pass, 4 fallan** (todos en
`tests/operator_preflight.rs`, ver H8). Sin cobertura, `cargo test` pasa entero en la CI.

Total medido: **59,5% de líneas** (11.403/19.161), **63,4% de funciones** (1.010/1.593),
**56,8% de regiones**. **Esta cifra es un mínimo, no la real**: 12 ficheros de test lanzan
`mr` con `env_clear()`, que borra `LLVM_PROFILE_FILE`, y el perfil de esas ejecuciones se
pierde (H8). Por eso salen al 0% módulos que sí tienen tests (`repair.rs`, `update.rs`).

| Fichero                           | Líneas | Funciones | Nota                                                                               |
| --------------------------------- | -----: | --------: | ---------------------------------------------------------------------------------- |
| `activation.rs`                   |   0,0% |        0% | probado vía `rollback`, perfil perdido (H8)                                        |
| `lifecycle.rs`                    |   0,0% |        0% | idem (`install`/`uninstall`)                                                       |
| `repair.rs`                       |   0,0% |        0% | idem (`tests/repair.rs` usa `env_clear`)                                           |
| `update.rs`                       |   0,0% |        0% | idem (`tests/update.rs`)                                                           |
| `native_audit.rs`                 |   0,0% |        0% | sin test conocido                                                                  |
| `registered/operator/evidence.rs` |   0,0% |        0% | sin test conocido                                                                  |
| `registered/operator/handlers.rs` |   1,5% |        1% | 963 líneas, el mayor hueco real                                                    |
| `doctor/native.rs`                |   3,0% |        8% |                                                                                    |
| `bin/mr-mcp.rs`                   |  14,2% |       14% |                                                                                    |
| `release.rs`                      |  26,8% |       25% | 1.089 líneas                                                                       |
| `catalog.rs`                      |  29,3% |       25% |                                                                                    |
| `migrations.rs`                   |  30,6% |       43% |                                                                                    |
| `bin/mr.rs`                       |  34,0% |       49% | análisis de argumentos de la CLI                                                   |
| `registered.rs`                   |  36,3% |       36% |                                                                                    |
| `registered/toolchain.rs`         |  40,9% |       69% |                                                                                    |
| `native_plan.rs`                  |  52,1% |       69% |                                                                                    |
| `sandbox.rs`                      |  52,9% |       62% |                                                                                    |
| 23 ficheros entre 60% y 85%       |        |           | `doctor*`, `plan_worker*`, `harness/*`, `surface.rs`, `hook.rs`, `deny_list.rs`…   |
| 12 ficheros ≥ 85%                 |        |           | `render/*`, `router.rs`, `release_lock.rs`, `packages.rs`, `registered/review.rs`… |

Tras corregir H8 en F0, la cifra real es **78,3% de líneas, 83,7% de funciones y 75,6% de
regiones** (tabla de F0). `repair.rs` pasa a 69%, `update.rs` a 87%, `release.rs` a 90% y
`registered/operator/handlers.rs` a 72%. Los huecos reales que quedan son `doctor/native.rs`
(3%), `bin/mr-mcp.rs` (14%), `registered/toolchain.rs` (41%), `registered.rs` (42%),
`native_plan.rs` (52%) y `sandbox.rs` (53%).

### 2.3 Rust: panel Tauri (`ui/src-tauri/`)

Comando: `cargo llvm-cov --manifest-path ui/src-tauri/Cargo.toml`. Resultado: **35 tests,
35 pass**. Total: **70,5% de líneas** (1.154/1.637), **62,6% de funciones**.

| Fichero      | Líneas | Funciones | Nota                                             |
| ------------ | -----: | --------: | ------------------------------------------------ |
| `lib.rs`     |   0,0% |        0% | los 10 comandos `machineroom_*` que invoca la UI |
| `main.rs`    |   0,0% |        0% | arranque (exclusión justificada)                 |
| `tray.rs`    |  27,3% |       33% | icono de bandeja y color de los pilotos          |
| `watch.rs`   |  60,3% |       73% | vigilancia de cambios                            |
| `cli.rs`     |  65,2% |       47% | modo línea de órdenes del panel                  |
| `journal.rs` |  67,6% |       50% | diario de acciones                               |
| `status.rs`  |  73,7% |       79% | cálculo de estado y pilotos LED                  |
| `cache.rs`   |  86,2% |       67% |                                                  |
| `probe.rs`   |  86,8% |       69% |                                                  |
| `report.rs`  |  87,0% |      100% |                                                  |
| `learn.rs`   |  89,1% |       83% |                                                  |
| `advice.rs`  |  92,9% |       80% |                                                  |
| `actions.rs` |  93,2% |       97% |                                                  |
| `alerts.rs`  |  97,3% |       89% |                                                  |

### 2.4 Frontend del panel (`ui/src/`, 17 módulos JS)

`ui/tests/frontend.test.mjs` tiene 13 tests con Playwright y un `window.__TAURI__` simulado.
En esta máquina **no se ejecutaron** (`not_run`): falta el paquete `playwright` en Node. No hay
medición de cobertura del JS.

### 2.5 Shell

28 scripts de producto y prueba (5.125 líneas). Los de producto son `scripts/smoke.sh`,
`check-structure.sh`, `preflight.sh`, `package-standalone-skill.sh`, `diagrams.sh`,
`cursor-user-rule.sh` y los de skills (`local-security/scripts/postura_seguridad.sh`,
`project-status/scripts/{check-product-structure,audit-repo,gate-husky}.sh`,
`project-definition-of-done/scripts/dep-health.sh`). Solo tienen `shellcheck` y algunos
`smoke_sh.sh`; no hay `bats` ni `kcov` instalados ni medición de cobertura.

## 3. Hallazgos que condicionan el plan

- **H1. El umbral de la CI mide los tests, no el producto.** `ci.yml` pasa
  `coverage-threshold: "77"` a `reusable-python.yml`, que ejecuta `pytest --cov` sin
  `source` ni `omit`: los ficheros de test (cerca del 99%) entran en el total. Con la misma
  suite, el total con tests da 78% y el del producto solo 73,4% de líneas. Tampoco mide ramas.
- **H2. El panel no se prueba en la CI.** Ningún workflow ejecuta `cargo test` en
  `ui/src-tauri` ni `node --test ui/tests/`. Sus 35 + 13 tests solo corren a mano.
- **H3. La cobertura de subprocesos no se recoge.** Validadores, `main()` y scripts de skill
  que los tests lanzan con `subprocess` cuentan como no ejecutados. coverage.py ≥ 7.10 lo
  resuelve con `[run] patch = ["subprocess"]` y `coverage combine` (el repo usa 7.18).
- **H4. Ramas en Rust.** `cargo llvm-cov --branch` exige toolchain nightly; con stable solo hay
  líneas, funciones y regiones. El plan usa regiones como sustituto de ramas en Rust.
- **H5. `make test` y la CI no ejecutan la misma suite.** `make test` omite
  `skills/project-status/scripts/test_*.py`; la CI recoge todo desde la raíz.
- **H6. Posible código muerto.** `tools/harness/activation.py` (portado a
  `runtime/src/activation.rs`) y `tools/harness/base.py` no tienen ningún import en el repo.
  Hay que decidir si se borran o se prueban antes de fijar objetivos (F0).
- **H7. 40 de 58 ficheros de `runtime/src` no tienen ningún `#[test]` propio**: toda su prueba
  llega por los 157 tests de integración del binario. Eso es correcto para la CLI, pero deja
  sin probar ramas internas difíciles de provocar desde fuera (errores de E/S, JSON corrupto,
  carreras de bloqueo).
- **H8. Los tests que limpian el entorno rompen la medición en Rust.** 12 ficheros de
  `runtime/tests/` lanzan `mr` con `env_clear()`. Con cobertura, el binario instrumentado
  escribe `default.profraw` en el directorio de trabajo: el perfil se pierde y, en
  `operator_preflight.rs`, el test que exige un directorio vacío falla (4 fallos). Hay que
  reenviar `LLVM_PROFILE_FILE` en un helper común de los tests (y que
  `operator_preflight.rs` ignore `*.profraw`) antes de cualquier objetivo en Rust.

## 4. Objetivos por módulo

Objetivo común: **100% de funciones ejecutadas** salvo exclusiones listadas en la sección 8
con motivo. Líneas y ramas según criticidad:

| Grupo                          | Módulos                                                                                                                                             |                                          Líneas | Ramas / regiones |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------: | ---------------: |
| A. Seguridad y ejecución       | `tools/execution/*`, `runtime/src/{deny_list,sandbox,hook,registered*,release_lock,activation}.rs`, `skills/local-maintenance/scripts/risk_gate.py` |                                           ≥ 95% |            ≥ 90% |
| B. Instalación y ciclo de vida | `runtime/src/{harness/*,release,lifecycle,update,repair,packages,migrations,promote}.rs`, `tools/harness/*`, `tools/version/*`                      |                                           ≥ 90% |            ≥ 85% |
| C. Plan y orquestación         | `runtime/src/{native_plan*,plan_worker*,plan_run,router,catalog}.rs`, `tools/workspace-router/*`, `tools/contracts/*`, `tools/plan_runtime.py`      |                                           ≥ 90% |            ≥ 85% |
| D. Diagnóstico y panel         | `runtime/src/doctor*`, `ui/src-tauri/src/*`, `ui/src/*.js`                                                                                          |                                           ≥ 90% |            ≥ 80% |
| E. Validadores y canon         | `tools/validate/*`, `tools/skill-index/*`, `tools/skill-router/*`, `tools/readiness/*`, `runtime/src/render/*`                                      |                                           ≥ 90% |            ≥ 80% |
| F. Scripts de skill            | `skills/*/scripts/*.py`                                                                                                                             |                                           ≥ 85% |            ≥ 75% |
| G. Shell de producto           | scripts de la sección 2.5                                                                                                                           | todos los caminos de salida probados con `bats` |                — |

El total del producto (sin tests) debe acabar en **≥ 90% de líneas y ≥ 80% de ramas** en
Python y **≥ 90% de líneas y regiones** en Rust.

## 5. Fases

Cada fase es un PR independiente con su propio commit de tests; ninguna baja un umbral ya
alcanzado. Orden por riesgo: primero lo que ejecuta o instala cosas en la máquina del operador.

### F0. Instrumentación y decisiones previas — hecho

- `config/coverage.toml`: `source = ["tools", "skills"]`, `branch = true`, `omit` de tests y
  `.venv`, `patch = ["subprocess"]`, `parallel = true`. Fichero propio y no
  `tools/pyproject.toml` para no cambiar el `pytest --cov` de la CI hasta que el hilo de
  workflows lo adopte (sección 9). Los `main()` lanzados por subproceso ya cuentan:
  `hygiene.py` pasa de 55% a 89% y `workspace-router/run.py` de 26% a 46% sin tests nuevos.
- `make coverage` → `scripts/coverage.sh`: carriles `python`, `runtime` y `ui` con informes en
  `.coverage-reports/` (ignorado). El frontend se añade en F4. Un carril cuya herramienta falta
  o cuyos tests fallan no deja informe y sale `not_run` (código 3).
- `tools/validate/coverage_ratchet.py` + `config/coverage-baseline.json` (versionado, 193
  ficheros): falla si un fichero baja en cualquier métrica. Admite una caída de 0,1 puntos o de
  3 elementos del fichero (líneas, ramas, funciones o regiones), lo que sea mayor: dos medidas
  seguidas del runtime difieren en 1 función de `native_adapter.rs` y de `router.rs` (bucle
  de supervisión con plazo). `--update` sube la base y nunca la baja; un fichero borrado sale
  de la comparación. Hacer deterministas esos dos tests queda en F1/F3.
- `make test` recoge lo mismo que la CI (`pytest` desde la raíz: 932 tests).
- H8 corregido: `runtime/tests/common/mod.rs` con `env_clear_keep_coverage()`, usado en los 12
  ficheros. Bajo cobertura pasan los 202 tests y no queda ningún `*.profraw` suelto.
- H6: `tools/harness/activation.py` y `tools/harness/base.py` retirados (sin ningún import
  desde v11.0.0; su función vive en `runtime/src/activation.rs`).

Base real tras F0 (sustituye a las cifras de la sección 2 como punto de partida):

| Carril       | Líneas | Ramas / regiones | Funciones                        |
| ------------ | -----: | ---------------: | -------------------------------- |
| Python       |  76,7% |      63,8% ramas | 1.125, de ellas 153 sin ejecutar |
| Runtime Rust |  78,3% |   75,6% regiones | 83,7% (1.333 de 1.593)           |
| Panel Tauri  |  70,5% |   69,4% regiones | 62,6% (129 de 206)               |

### F1. Grupo A: seguridad y ejecución — hecho (v12.10.1)

Python, `tools/execution/`:

| Superficie                                                                                                                                                                                    | Casos                                                                                                                     | Prueba de rotura                           |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| `registry.py`: `registry_path`, `schema_path`, `get_tool`, `load_execution_contract_for_skill`, `_check_tools_against_catalog`, `_check_runtime_ops`, `tools_operation_ids`, `check_registry` | registro válido, operación desconocida, esquema inválido, herramienta no declarada en catálogo, op de runtime sin handler | lista de errores exacta y código de salida |
| `evidence.py`: `_lstat_type`, `_path_confined`, `_declared_artifacts`, `new_run_id`, ramas de digest                                                                                          | ruta fuera de la raíz, enlace simbólico, artefacto ausente, digest stale, `run_id` repetido                               | evidencia rechazada con motivo             |
| `ops.py`: `_execute_argv`, `_run_subprocess`, `run_operation(argv=…)` rechazado                                                                                                               | éxito, salida ≠ 0, timeout, argv prohibido                                                                                | resultado estructurado y efecto            |
| `approval.py`: `ApprovalProvider.decide`, `InteractiveProvider.decide`, `sys_stdin_isatty`                                                                                                    | sí, no, sin TTY (deniega), entrada vacía                                                                                  | decisión devuelta                          |
| `deny_list.py`, `preflight.py`                                                                                                                                                                | cada patrón de la lista con un positivo y un negativo cercano                                                             | bloqueo / paso                             |

Rust: `deny_list.rs`, `sandbox.rs`, `hook.rs` (`session-start`, `route-context`,
`shell-gate` × protocolos `claude`, `grok-tui`, `cursor`), `registered.rs` y
`registered/{operator,review,toolchain,artifacts}.rs`, `release_lock.rs`, `activation.rs`.
Añadir `#[cfg(test)] mod tests` para las ramas internas (H7): JSON corrupto, permisos,
bloqueo ocupado, rollback con dos slots, enlace simbólico inesperado. Paridad: un test de tabla
que pase los mismos comandos por `tools/execution/deny_list.py` y `runtime/src/deny_list.rs` y
exija el mismo veredicto.

`skills/local-maintenance/scripts/risk_gate.py`: cada nivel de riesgo y cada combinación de
banderas.

Resultado: `tools/execution` queda entre 97% y 100% de líneas y entre 93% y 100% de ramas, y
`risk_gate.py` en 98% y 100%. En Rust, `deny_list.rs` llega a 98% de líneas, `operator.rs` a 96%,
`release_lock.rs`, `review.rs`, `handlers.rs` y `artifacts.rs` a 93–94%, `hook.rs` a 91% y
`activation.rs` a 89%. La paridad de la deny list se prueba con 43 comandos en
`runtime/tests/deny_list_parity.rs`. Los tests sacaron a la luz los fallos que enumera el
CHANGELOG de la 12.10.1, el más grave en `risk_gate.py`.

`registered.rs`, `registered/toolchain.rs` y `sandbox.rs` se completan en F5.

`risk_gate.py` clasifica cada orden encadenada por separado, por decisión del operador
(2026-12-21). Su regla R1 para `rm` en `/tmp/` nunca se aplica a `rm -rf /tmp/x`, que es R3: es una
decisión de política y no se ha cambiado.

### F2. Grupo B: instalación, actualización y ciclo de vida — hecho (v12.9.3)

- CLI `mr` (`runtime/src/bin/mr.rs`): matriz de la sección 6. Para cada subcomando, un test de
  análisis de argumentos que cubra cada bandera, cada bandera repetida o incompatible
  (`--repo` con `--user`, `--latest` con `--version`, `--components full` en `codex`) y la
  salida de uso con código 2. Extraer el análisis a funciones puras si hace falta para probarlo
  sin lanzar el binario.
- `harness/install.rs`, `harness/verify.rs`, `harness/layout.rs`: instalación, verificación y
  desinstalación para los cinco arneses (`grok-build`, `codex`, `opencode`, `claude-code`,
  `cursor`) en proyecto y usuario, con fallo a mitad (disco lleno simulado, permiso denegado) y
  comprobación de que no queda instalación a medias.
- `release.rs` (el fichero más grande, 1.354 líneas), `update.rs`, `lifecycle.rs`,
  `packages.rs`, `migrations.rs`, `promote.rs`, `repair.rs`: descarga simulada con firma
  válida, inválida y ausente; downgrade con y sin `--allow-downgrade`; ventana de
  mantenimiento dentro y fuera; canal `stable` y `beta`.
- Python: `tools/harness/{bootstrap,installer,runtime,arch_canary,subprocess_run,policy}.py`,
  `tools/version/{bump,cut_tag}.py` con un repositorio git temporal (`git init` en `tmp_path`):
  sin cambios, cambios que exigen bump, changelog ausente, tag existente. `cut_tag` nunca hace
  push en el test (doble de `git`).

Resultado: los módulos del grupo B quedan entre 89% y 98% de líneas en Rust y entre 95% y 100%
en Python (`tools/harness`, `tools/version`). Los tests sacaron a la luz los fallos que
enumera el CHANGELOG de la 12.9.3, el más grave en `mr uninstall`. `mr.rs` (89,2%) roza el
90%: le faltan sobre todo ramas de `catalog`, `route`, `doctor` y de los trabajadores internos de
plan y sandbox, que son de otros grupos. `cut_tag.py` se prueba contra
un remoto local en `tmp_path`, no con un doble de `git`.

### F3. Grupo C: plan y orquestación — hecho (v12.10.0)

- `tools/workspace-router/run.py`: cada `_cmd_*` (`init`, `list`, `status`, `migrate_state`…)
  y `_parse_args` con éxito y con estado corrupto; `--bump` rechazado.
- `task_lifecycle.py`: `await_task`, `_interrupt_task`, `block_task`, `cancel_task`,
  `_native_transition` con un worker falso.
- `tools/plan_runtime.py`: worker presente, ausente, no ejecutable y con salida no JSON.
- `tools/contracts/*`: `env.py`, `loader.py` (YAML inválido, clave ausente),
  `validate_contracts.py` en proceso además de por subproceso, `render_execution_contract.py`
  con `--check` desincronizado.
- Rust: `native_plan.rs`, `native_plan/{exec,state}.rs`, `plan_worker*.rs` (recibos, árbol,
  transiciones, worktrees, evidencia, calendario), `plan_run.rs`, `router.rs`, `catalog.rs`:
  transición válida e inválida de cada estado, recibo con digest alterado, worktree ya
  existente, plan con ciclo.

Resultado: los módulos del grupo C quedan entre 91% y 100% de líneas, salvo
`native_adapter.rs` (89,2%). El CHANGELOG de la 12.10.0 enumera los fallos corregidos.
`status.yaml` admite un solo plan activo y ninguna orden lo cerraba; el operador decidió añadir
`mr plan close`, que entra en esta misma fase.

### F4. Grupo D: diagnóstico y panel — hecho (v12.10.3)

- `runtime/src/doctor*.rs`: cada comprobación con su caso verde, ámbar (aviso) y rojo (error),
  y `--fast`, `--sandbox`, `--native`.
- Panel Tauri: sacar la lógica de los 10 comandos de `lib.rs` (`machineroom_status`,
  `_refresh`, `_report`, `_actions`, `_action_plan`, `_action_run`, `_journal`, `_advice`,
  `_autostart`, `_route`) a funciones que reciban el `Prober` y probarlas sin ventana; `tray.rs`
  con la tabla estado → color de piloto (verde, azul, ámbar, rojo); `watch.rs`, `cli.rs`,
  `journal.rs` con directorios temporales.
- Frontend: tests de módulo con `node --test` para los módulos sin DOM (`router.js`,
  `store.js`, `time.js`, `keys.js`, `palette.js`, `api.js` con `invoke` simulado,
  `clipboard.js`); las vistas (`views/*.js`, `action-dialog.js`) siguen con Playwright y se
  añade cobertura JS con `page.coverage` de Chromium convertida a informe (herramienta a
  elegir y verificar en F0, sin dependencia nueva sin aprobación).
- Requisito local: instalar `playwright` para Node (sin sudo) o declarar el carril `not_run`.
- Resultado: la cobertura JS se midió una vez con `page.coverage`, sin informe permanente ni
  dependencia nueva. Quedan sin cubrir el pegamento de ventana (`lib.rs`, `main.rs` y la
  construcción de la bandeja en `tray.rs`).

### F5. Grupos E, F y G: validadores, scripts de skill y shell — hecho (v12.10.6)

Primera parte hecha (v12.10.4): `tools/validate`, `skill-index`, `skill-router`, `readiness` y
`native_hook.py`.

Segunda parte hecha (v12.10.5): los scripts Python de `local-maintenance`, `local-security`,
`project-status` y `web-compliance`.

Tercera parte hecha (v12.10.6): `bats-core` (aprobado por el operador, 2026-12-22) sobre los scripts
de shell de producto, en `scripts/tests/shell/`, y los tests de `registered.rs`, `toolchain.rs` y
`sandbox.rs`. El código que corre dentro de bubblewrap lo prueba `runtime/tests/registered_guest.rs`,
pero `llvm-cov` no lo cuenta porque el invitado no puede escribir su perfil fuera del sandbox: por
eso `registered.rs` (72%) y `toolchain.rs` (78%) siguen por debajo del objetivo. Fuera:
`scripts/rename-skills.sh`, una migración ya hecha que cita un script que no existe. La CI no lanza
`bats` hasta que se aplique el punto 5 de la sección 9.

- `tools/validate/*`: un fixture mínimo de repo por validador con un caso que pase y uno por
  cada regla que falle (`hygiene`, `skill_spec`, `release_coherence`, `contract_parity`,
  `private_denylist`, `agents`, `license_gate`…); el `main()` probado en proceso.
- `tools/skill-index`, `tools/skill-router` (incluido `_run_interactive`, `_emit_abstain`),
  `tools/readiness` (`cli.py`, `release_gate.py`, `reporting/*`, `staging/offline.py`).
- `skills/local-maintenance/scripts/*`: `common.py` (`detect_pkg_mgr`, `sysctl_get`,
  `sshd_effective`…), `clean_routine.py`, `snapshot_state.py`, `report_render.py`,
  `session_logger.py`. **Todo con raíz falsa en `tmp_path` y dobles de `subprocess`**: ningún
  test toca `/var`, `/etc`, el gestor de paquetes ni el firmware de la máquina real.
- `skills/local-security`, `skills/project-status`, `skills/web-compliance` (`audit_page.fetch`
  con servidor HTTP local, nunca red externa).
- Shell: proponer `bats-core` como dependencia de desarrollo (necesita aprobación del operador
  para instalarla) con un test por camino de salida de cada script de producto; `kcov` para
  medir, si está disponible, sin hacerlo obligatorio.

### F6. Calidad de las aserciones

- Pruebas de mutación en los módulos del grupo A y en `status.rs` del panel:
  `mutmut` en Python y `cargo-mutants` en Rust (versiones y opciones a verificar con su
  documentación antes de usarlos). Objetivo: ≥ 85% de mutantes eliminados en el grupo A.
- Tests de propiedades (`hypothesis`, `proptest`) solo donde hay invariantes claros: deny list,
  confinamiento de rutas, digest de árbol, análisis de frontmatter. Cualquier dependencia nueva
  se propone antes en el PR de la fase.
- Revisión de tests existentes sin aserción real o que solo comprueban `exit 0`.

## 6. Matriz de la CLI `mr`

Todos los subcomandos ya aparecen en algún test de `runtime/tests/`. Lo que falta es cubrir
cada combinación de banderas y cada error. Para cada fila: caso correcto, `--json` válido,
`--dry-run` sin efecto en disco (cuando existe), bandera desconocida o repetida (código 2),
dependencia ausente (`blocked`, no PASS).

| Subcomando                                                                                 | Ficheros de test actuales                            | Casos a añadir                                              |
| ------------------------------------------------------------------------------------------ | ---------------------------------------------------- | ----------------------------------------------------------- |
| `status`                                                                                   | `cli.rs`, `runtime.rs` y 7 más                       | repo inexistente, `.machineroom/` corrupto                  |
| `doctor` (`--fast`, `--sandbox`, `--native`, `--harness`)                                  | `doctor.rs`, `claude_doctor.rs`, `cursor_policy.rs`… | cada arnés × verde/ámbar/rojo                               |
| `validate` (`--release`, `--development`, `--print-index`, `--write-index`, `--sync-docs`) | `verify.rs`, `parity.rs`                             | índice desincronizado, release sin manifiesto               |
| `package`                                                                                  | `packages.rs`                                        | `--check` con paquete distinto, `--out` no escribible       |
| `install` / `uninstall`                                                                    | `install.rs`, `harness_install.rs`, `coexistence.rs` | `--components` × arnés, `--verify`, fuente sin firma        |
| `update` (`--check`, `--apply`, `--auto`, canal, ventana)                                  | `update.rs`, `cli.rs`                                | ventana mal formada, canal desconocido                      |
| `diagnose` / `repair` / `verify`                                                           | `repair.rs`                                          | reparación parcial, `--dry-run` sin escritura               |
| `runtime-sync` / `rollback`                                                                | `install.rs`, `update.rs`                            | sin slot previo, `--latest` sin red                         |
| `promote`                                                                                  | `promote.rs`                                         | `--run` inexistente, `--apply` sin evidencia                |
| `route`                                                                                    | `routines.rs`                                        | texto vacío, `--top 0`, catálogo ausente                    |
| `hook`                                                                                     | `hook.rs`                                            | protocolo desconocido, entrada JSON inválida                |
| `render`                                                                                   | `render.rs`                                          | `--check` desincronizado                                    |
| `surface`                                                                                  | `coexistence.rs`                                     | superficie desconocida                                      |
| `release lock`                                                                             | `release_lock.rs`                                    | `--append` con versión repetida                             |
| `plan`, `plan-operation`, `review`, `run`                                                  | `plan_exec.rs`, `operator_*.rs`                      | operación no registrada, `--params` inválido                |
| `mr-mcp` (`tools/list`, `tools/call`, banderas `--allow-*`)                                | `runtime.rs`                                         | método desconocido, permiso no concedido, peer con otro UID |

## 7. Comandos

Medición usada para la sección 2 (reproducible):

```bash
uv run --project tools --frozen pytest tools/ skills/ -q --cov=tools --cov=skills --cov-branch --cov-report=json:py-cov.json
cargo llvm-cov --locked --manifest-path runtime/Cargo.toml --no-report --no-fail-fast
cargo llvm-cov report --manifest-path runtime/Cargo.toml --summary-only --json --output-path rs-runtime.json
cargo llvm-cov --locked --manifest-path ui/src-tauri/Cargo.toml --summary-only --json --output-path rs-ui.json
node --test ui/tests/*.test.mjs
```

Tras F0: `make coverage` y `uv run --project tools python3 tools/validate/coverage_ratchet.py`.

## 8. Exclusiones justificadas

Solo se excluye de los objetivos, con marca en el código (`# pragma: no cover` o
`#[cfg_attr(coverage_nightly, coverage(off))]`) y una línea de motivo:

- `ui/src-tauri/src/main.rs` y el arranque de ventana de Tauri: los cubre
  `scripts/tests/test_panel_desktop.sh` con el binario real.
- Ramas que dependen de la arquitectura o del sistema (`cfg(target_os)` distinto de Linux).
- Código defensivo inalcanzable demostrado (p. ej. tras un `match` exhaustivo).

Cualquier otra exclusión se discute en el PR de su fase.

## 9. Cómo se hará cumplir en la CI (propuesta; los workflows los lleva otro hilo)

No se tocan `.github/workflows/**` en este plan. Cambios propuestos para ese hilo:

1. `reusable-python.yml`: usar la configuración de F0 (`source`, `omit`, `branch`,
   `patch = subprocess`) y sustituir el umbral único de 77 por `coverage_ratchet.py`.
2. Nuevo job del panel: `cargo test` y `cargo llvm-cov` en `ui/src-tauri` y
   `node --test ui/tests/` con Playwright y Chromium (H2).
3. `cargo llvm-cov` en el job del runtime (hoy solo `cargo test` en musl), con el informe
   comparado por el mismo ratchet.
4. Job semanal (no bloqueante) de pruebas de mutación del grupo A (F6).
5. `bats` en el job de gates junto a `shellcheck` (dependencia aprobada): `npm ci` y
   `make test-shell`.

Ninguno de estos jobs puede marcar PASS si su herramienta falta: sale `not_run` con código 3,
como el resto de carriles del repo.

## 10. Fuera de alcance

- Implementar los tests (empieza tras aprobar este plan).
- Editar `.github/workflows/**`.
- Instalar paquetes del sistema con sudo (`bats`, `kcov`, Chromium del sistema).
- Pruebas con agentes reales y en Omarchy: `tasks/plan-pruebas-omarchy.md`.
