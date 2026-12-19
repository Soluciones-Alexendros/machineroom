# Reauditoría v11.3.1 → 12.0.0 — 11 de diciembre de 2026

Este informe cierra la verificación que dejó abierta la auditoría remota del 2026-12-11, interrumpida por un HTTP 429 de la API de GitHub. Se basa en el checkout local en `43438b4` (tag `v11.3.1` + ADR-0030). Cada hallazgo crítico o alto, y los medios N10 a N12, tuvo al menos dos lecturas independientes: una propia y la de uno o dos subagentes con la instrucción de refutarlo. N10 y N11 se comprobaron además con un experimento en un directorio temporal.

## Resumen ejecutivo

- **Baseline sin cambios.** Pasan `make validate`, `cargo test` (138 pruebas y 2 ignoradas con motivo), `make test` (829 pruebas y 1 omitida), `make smoke` y la matriz e2e local de los tres arneses. Los carriles nativos de Codex y OpenCode quedan en `not_run`: falta el binario o el opt-in. El carril de Cursor falla en la sonda de política porque el agente remoto termina con `agent_exit=1`.
- **Alto, confirmado (N1 y N10).** La instalación documentada ejecuta `bin/mr` antes de autenticar el tarball. Además, `mr install --source` instala, y también degrada, un árbol sin autenticar y sin avisar.
- **N2 era en parte falso.** Los tags `v11.1.0` a `v11.3.1` existen. Lo que falla es el orden del CHANGELOG y que `11.2.0` tiene sección pero no tag.
- **Python sigue siendo un requisito real** para los hooks de grok-build (`--components full`), para el enrutado documentado y para generar el lock de la release, aunque la documentación diga que no hace falta. El hook `route_context.py` llama a `mr route`, que no existe.

## Baseline (antes de cualquier cambio)

| Comando                                       | Resultado                                                                      |
| --------------------------------------------- | ------------------------------------------------------------------------------ |
| `make validate`                               | exit 0 («All checks passed»)                                                   |
| `cargo test --locked` (runtime)               | exit 0: 138 pasan, 2 `#[ignore]` (`runtime/tests/runtime.rs:348,454`)          |
| `make test`                                   | exit 0: 829 pasan, 1 omitida                                                   |
| `make smoke`                                  | exit 0                                                                         |
| `test_codex_native.sh`                        | exit 3 `not_run`: no hay `codex` en `PATH`                                     |
| `test_grok_native.sh`                         | exit 0: 18 skills descubiertas                                                 |
| `test_opencode_native.sh`                     | exit 3 `not_run`: hace falta `MR_OPENCODE_NATIVE_OPT_IN=1`                     |
| `make e2e-orchestration`                      | `plan_exec` 7/7; Cursor: `cursor-native-policy` falla con `agent_exit=1` (N17) |
| `test_e2e_install_matrix.sh` (payloads A y B) | PASS en grok-build, codex y opencode (11.3.1 → 11.3.2)                         |

`make validate-harnesses` se detiene en el primer `not_run` (Codex) y no ejecuta los siguientes carriles; por eso se lanzaron por separado.

## Hallazgos de la auditoría remota

| Id  | Estado                           | Evidencia                                                                                                                                                                           |
| --- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| N1  | **Confirmado, alto**             | `docs/install.md:34-42` y `scripts/bootstrap.sh:142-152` ejecutan `bin/mr` sin verificar, y es ese mismo binario el que se autentica (`release.rs:147-170`). Hubo dos verificadores |
| N2  | Parcial (falso positivo en tags) | Los tags `v11.1.0`, `v11.2.1`, `v11.3.0` y `v11.3.1` existen. El CHANGELOG está desordenado (`CHANGELOG.md:7-79`) y `11.2.0` no tiene tag                                           |
| N3  | Confirmado                       | `README.md:39,58`: `diagnosticar`, `auditar` y cinco operaciones de host quedan en `blocked`                                                                                        |
| N4  | Confirmado y ampliado            | Ver N12                                                                                                                                                                             |
| N5  | Confirmado                       | Hay shims en la raíz y en `scripts/`. Siguen consumiéndolos `release.yml:353`, `ci.yml:448` y `packaging/arch/stage.sh:13,29`, además de unos 20 tests y documentos                 |
| N6  | Falso positivo                   | `.cursor/` y `.cursor-plugin/` son fuente declarada (`AGENTS.md`, `README.md:113-125`)                                                                                              |
| N7  | Falso positivo en lo esencial    | Todas las acciones están fijadas por SHA. `continue-on-error` solo aparece en readiness semanal; `\|\| true` solo en un `ls` de diagnóstico (`reusable-rust.yml:140`)               |
| N8  | Aceptado en ADR                  | `ADR-0030`; falta enlazarlo desde `docs/install.md`                                                                                                                                 |
| N9  | Confirmado                       | Ejemplo con `machineroom-11.2.1` en `docs/install.md`                                                                                                                               |

## Hallazgos nuevos

- **N10 (alto, confirmado con experimento).** Sin `SHA256SUMS` junto al árbol, `verify_tree` (`runtime/src/release.rs:504-513`) solo contrasta el árbol con su propio `machineroom.lock`. El guard de downgrade solo se aplica a descargas (`release.rs:1047-1048`, `work.is_some()`). En el experimento, una 1.0.0 con contenido manipulado sustituyó a una 2.0.0 con rc=0 y sin aviso. El manifiesto registró `origin: "release:1.0.0"` aunque el origen era local.
- **N11 (medio, parcial).** `doctor --fast` recalcula el digest de todo el runtime (`runtime/src/lib.rs:143-172`) y detecta manipulaciones ingenuas. Pero en instalaciones locales `check_verified` no compara contra el lock (`release.rs:564-573`), así que basta reescribir también `.runtime-manifest.json` para que pase.
- **N12 (medio, confirmado).**
  - Los hooks de grok-build `full` ejecutan `python3` (`runtime/src/harness/install.rs:322-402`, `.cursor/hooks.json`). `shell_gate.py`, que es `failClosed`, deniega los comandos filtrados si no hay Python.
  - El enrutado solo existe en Python (`README.md:130-132`, `AGENTS.md:40`); `router::route` solo lo llaman los tests (`runtime/src/router.rs:300,399-448`).
  - La release genera el lock con `python3 -m harness.bootstrap` (`release.yml:143`).
  - La documentación afirma lo contrario en `README.md:21,54`, `docs/install.md:23` y `runtime/src/harness/mod.rs:5`.
- **N13 (bajo).** Las dos pruebas `#[ignore]` tienen motivo escrito, pero ningún carril de CI las ejecuta.
- **N15 (medio, confirmado).** El snippet usa `/tmp/mr-release` fijo, sin `set -e`, con `mkdir -p` sobre un directorio que puede ser ajeno, y el glob `machineroom-*`. Eso permite ejecutar un `bin/mr` sembrado en un host multiusuario.
- **N16 (medio, confirmado).** `.cursor/hooks/route_context.py:50` invoca `mr route --context`, que no existe. El hook responde siempre «no catalog match» sin avisar.
- **N17 (bajo).** Cuando el agente de Cursor no arranca (`agent_exit≠0`), la sonda `cursor-native-policy` da `fail` en lugar de `blocked` (`runtime/src/doctor/cursor.rs:390-399`).
- **N18 (bajo).** `gh attestation verify` no fija `--signer-workflow` (`release.rs:165`), y `MR_BOOTSTRAP_REPOSITORY` cambia el repositorio contra el que se verifica (`release.rs:172-175`).
- **N19 (bajo).** `tools/orchestrator/`, `tools/site_catalog/` y `tools/email/` no tienen ficheros versionados; solo quedan `__pycache__` locales.

## Hallazgos durante la implementación (2026-12-12)

Los verificadores independientes revisaron las correcciones y encontraron estos
fallos, que se corrigieron en la misma pila de PRs (#219 → #220 → #221):

- **N20 (alto, regresión confirmada).** El rebase de #138 (`886e0d2`) sacó
  `pub mod router;` y `pub(crate) mod native_audit;` de `runtime/src/lib.rs`, junto
  con el subcomando `route` y el despacho de `plan_run`. Desde entonces esos ficheros
  no se compilaban y sus tests no se ejecutaban. Consecuencias: **N3 era una
  regresión** y no una carencia (las rutinas `auditar` y `diagnosticar` ya tenían
  código nativo), y N16 tenía la misma causa. Se corrige en #220 y lo cubre
  `runtime/tests/routines.rs`.
- **N21 (alto).** Con la primera corrección de N10, un árbol `--source` colocado
  junto a un `.tar.gz` y un `SHA256SUMS` auténticos se instalaba como `release`
  aunque se hubiera modificado y se hubiera regenerado su lock: el archivo
  autenticado nunca se comparaba con el árbol. Corrección: `bind_tree`. Tiene test de
  regresión con comprobación de mutación.
- **N22 (medio, carrera reproducida).** El árbol se lee dos veces, una para verificar
  y otra para copiar, y `write_installed_inventory` volvía a sellar la copia. Un árbol
  reescrito entre las dos lecturas quedaba instalado con la procedencia del
  verificado, y la carrera se ganó en el intento 31. Corrección: `check_stage`. Tras
  ella, 0 instalaciones manipuladas en 80 intentos.
- **N23 (bajo).** Las versiones 1.0.229 de `serde`, `serde_core` y `serde_derive`
  estaban _yanked_, y el runtime no tenía auditoría de dependencias. Se añade
  `dependency-audit.yml` (#221).
- **N13 reclasificado.** El test de UID ya corría en CI con `--ignored`. El del
  sandbox necesita el build `musl` estático, porque el invitado de bwrap no monta
  `/usr`; con ese build pasa en local.
- **Consumidores rotos por la retirada de shims, detectados en revisión:** el paso de
  CI que llamaba al `test_doctor.py` borrado, el canary de Arch (sin
  `--allow-unauthenticated` y con llamadas a `doctor.py`), y el smoke post-release
  (`HOME` inexistente y versión `latest` en lugar de la publicada).
- **`repair --source` no necesita el opt-in.** Repara anclado a los digests del
  manifiesto instalado, así que un árbol sin autenticar no puede inyectar contenido.

## Estado E1–E14

| Id  | Estado    | Evidencia                                                                                             |
| --- | --------- | ----------------------------------------------------------------------------------------------------- |
| E1  | Corregido | El único `bash …sh` documentado es `run-validation.sh` (`README.md:238`), que existe                  |
| E2  | Corregido | Índice generado por `mr validate --write-index`; snapshot `docs/architecture/skill-index-11.0.0.json` |
| E3  | Corregido | `runtime/src/bin/mr.rs:723-728`; test `runtime/tests/install.rs:111-121`                              |
| E4  | Corregido | Hueco documentado en `docs/architecture/decisions/README.md:31,48`                                    |
| E5  | Corregido | `.machineroom/project.yaml` declara rust y cargo; python y pip siguen siendo ciertos (N12)            |
| E6  | Corregido | `templates/harness/status.yaml` con esquema v2 completo                                               |
| E7  | Parcial   | La sección 10.1.6 existe, pero el orden de secciones está roto (N2)                                   |
| E8  | Corregido | Un único `result.schema.json` (`config/readiness/schemas/`)                                           |
| E9  | Corregido | Referencias web-owasp como stubs `canonical:` (#216)                                                  |
| E10 | Corregido | `reusable-preflight.yml` es el primer job de `ci.yml`                                                 |
| E11 | Corregido | `templates/product/.template-sync.json` lo controla `release_coherence.py`                            |
| E12 | Corregido | Sin sintaxis de enlace markdown inválida en este informe                                              |
| E13 | Corregido | Tabla de fuentes y generados en `README.md:113-125`                                                   |
| E14 | Pendiente | Los shims siguen vivos; se retiran en la 12.0.0 (N5)                                                  |

## Estado M1–M18

| Id  | Estado    | Evidencia o deuda                                                                                                                                |
| --- | --------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| M1  | Parcial   | Un binario `mr` más `mr-mcp`; la deuda está en M11/M12                                                                                           |
| M2  | Parcial   | Shims vivos (N5)                                                                                                                                 |
| M3  | **Falla** | N1, N10 y N11: la verificación no es fail-closed en el bootstrap ni en `--source`                                                                |
| M4  | Corregido | Journal y `RENAME_EXCHANGE` en `activation.rs`; la matriz e2e cubre el rollback                                                                  |
| M5  | Parcial   | `tools/harness/doctor.py` y `packaging/arch/doctor.sh` siguen como shims                                                                         |
| M6  | Corregido | `repair.rs` y `runtime/tests/repair.rs` (6 pruebas)                                                                                              |
| M7  | Corregido | `update.rs` y `runtime/tests/update.rs` (8 pruebas); el delta es por digest y la descarga sigue siendo completa (`docs/update-migrations.md:38`) |
| M8  | Parcial   | `skills/registry.yaml` es fuente única; `tools/skill-index/generate.py` delega                                                                   |
| M9  | Parcial   | Hay 6 perfiles en `agents/*.yaml`, generados para grok-build y opencode; Codex no recibe perfiles (#168 exige «cada arnés»)                      |
| M10 | Corregido | Paquetes con digest por fichero (`harness/install.rs`), sin symlinks                                                                             |
| M11 | Parcial   | `tools/harness/*.py` sigue vivo (`installer.py`, `runtime.py`, `bootstrap.py`), en contra del criterio de #170                                   |
| M12 | Parcial   | El núcleo ejecutor es nativo, pero quedan restos runtime de Python (N12)                                                                         |
| M13 | Parcial   | El comando no se prueba en CI ni en un contenedor limpio, como exige #172, y además es inseguro (N1)                                             |
| M14 | Parcial   | Circuito único con tag idempotente; CHANGELOG desordenado (N2)                                                                                   |
| M15 | Corregido | Spike y `ADR-0030`                                                                                                                               |
| M16 | Corregido | Matriz e2e de 3 distros por 3 arneses en `ci.yml`; PASS en local                                                                                 |
| M17 | Parcial   | «Fuente única por concepto» con `docs_ssot.py`; falta una ADR que redefina el criterio                                                           |
| M18 | Corregido | `common.schema.json` y gate `schema_ssot.py`                                                                                                     |

## Cambios respecto al plan de la auditoría remota

1. N1 se amplía a `scripts/bootstrap.sh` y al `/tmp` y glob del snippet (N15). La corrección añade `--signer-workflow` (N18).
2. Se añade N10 como alto. La ruta `--source` falla cerrada salvo con `--allow-unauthenticated`, por decisión del operador del 2026-12-11.
3. Los shims se retiran ya, no en «la siguiente major». La próxima versión es **12.0.0**.
4. N2 y N7 se rebajan por falsos positivos parciales.
5. La matriz e2e de CI usa `--source` sin `SHA256SUMS`, así que tras N10 pasa `--allow-unauthenticated` de forma explícita. El camino autenticado lo cubre `test_install_snippet.sh` con un `gh` simulado.
6. El repo exige subir `package.json` cuando un PR toca workflows o el CHANGELOG, y cada push a `main` por delante del tag publica una release. Por eso la 12.0.0 se prepara en #219 y las fases 2-4 se apilan sobre él: el merge final corta una sola release.
7. N3 deja de ser «generador nativo o retirada»: se restaura el código existente (N20).

## Addendum — cierre tras v12.0.0 y v12.1.0 (2026-12-19)

Publicación **v12.0.0** (PR #225) y endurecimiento **v12.1.0** (PR #226, squash en `main` el 2026-12-19). Este addendum no re-ejecuta la matriz completa de la tabla de baseline; referencia las releases y los PRs absorbidos (#219–#222 → #224/#225/#226).

| Id / fila         | Estado tras 12.1.0      | Notas                                                                            |
| ----------------- | ----------------------- | -------------------------------------------------------------------------------- |
| N1, N10, N15, N18 | **Corregido** en 12.0.0 | Instalación autenticada, `bind_tree`, `check_stage`, snippet endurecido          |
| N3, N16, N20      | **Corregido**           | Rutinas nativas y `mr route` restaurados (#220)                                  |
| N5, E14, M2, M5   | **Corregido** en 12.0.0 | Retirada de shims documentada en CHANGELOG 12.0.0                                |
| M3                | **Corregido** en 12.0.0 | Fail-closed en bootstrap y `--source` salvo opt-in explícito                     |
| N17 (parcial)     | **Mejorado** en 12.1.0  | Diagnóstico Cursor y políticas de shell (PR #226)                                |
| N12, M12          | **Parcial**             | Alcance Python documentado en ADR-0031; hooks y lock de release siguen en Python |
| N2, E7, M14       | **Parcial**             | Orden CHANGELOG; no bloquea release                                              |

**v12.1.0 (PR #226):** gate de shell más estricto (variantes `rm -f -r` bajo `/tmp` siguen en deny), límite de clave de aprobación >4096 bytes, aviso de digest solo con componente de ruta `__pycache__`, tests de regresión asociados.

**Pendiente operativo (fuera de este informe histórico):** issue #227 (informes JSON de `local-maintenance` en XDG state), Renovate #223 tras tag estable, y deuda M9/M11/M17 sin cambio de severidad.
