# Plan: v11.0 — Monolito Rust `mr`

> Plan canónico de este incremento. Fuente de verdad. No crear trackers paralelos.
> Base: `main` en `886378e`, producto **10.1.7** (release `v10.1.7` publicada).
> Rama de integración: `plan/v11-monolito-rust-mr`. PRs de tarea con squash hacia la rama de plan; check único `ci-gate`.
> Implementación autorizada por el operador (2026-12-10). Publicación (tag/release) y cambios
> en `.github/**` siguen requiriendo autorización explícita.

## Protocolo de ejecución

- Un worktree y una rama de tarea por fase: `feat/v11-<fase>-<slug>`, creada desde
  `plan/v11-monolito-rust-mr`.
- Cada fase entrega un PR de tarea hacia `plan/v11-monolito-rust-mr` con squash auto-merge
  y `ci-gate` verde.
- Olas por colisión de ficheros: una fase no arranca mientras otra del mismo módulo
  (`mr.rs`, `release.rs`, `doctor.rs`, `catalog.rs`, `activation.rs`) tenga un PR abierto.
- Prohibido tocar `.github/**`, publicar tag/release o fusionar el PR del plan sin orden.

## Objetivo

Un solo binario `mr` (Rust) que exponga skills, instrucciones y agentes a Grok Build,
Codex y OpenCode desde una sola fuente, instalable, actualizable y autorreparable en un
golpe. Al cerrar M12 no queda ninguna funcionalidad que exija invocar Python, shell o
Node directamente para operar el producto; `MR_CORE` deja de existir.

## Decisiones cerradas

| #   | Decisión                    | Valor                                                                               |
| --- | --------------------------- | ----------------------------------------------------------------------------------- |
| D1  | Slug y rama                 | `plan-v11-monolito-rust-mr` / `plan/v11-monolito-rust-mr`                           |
| D2  | Delta de auto-update (#166) | Digest por archivo; descargar solo lo cambiado (sin bsdiff)                         |
| D3  | Ciclo de vida de shims      | v11: avisan por stderr y delegan en `mr`; retirada con exit 2 en la siguiente major |
| D4  | Granularidad de PRs         | Una fase = un PR de tarea (M2–M12, 11 PRs)                                          |
| D5  | promote / host-ops (#171)   | Implementar nativas en v11 (no declarar `not_applicable`)                           |
| D6  | Retirada de `MR_CORE`       | Subcomando a subcomando, solo con matriz verde (ADR-0025)                           |

## Grafo de dependencias

```
M2 (#161 CLI único + shims)
 ├── M3 (#162 verify fail-closed) → M4 (#163 rollback atómico) → M7 (#166 auto-update)
 ├── M5 (#164 doctor unificado) → M6 (#165 diagnose→repair→verify)
 ├── M8 (#167 registro skills) ─┬─ M9 (#168 perfiles agente)
 │                              └─ M10 (#169 skills como artefactos)
 └── M11 (#170 adaptadores nativos)          ─┐
                                              ▼
                              M12 (#171 retirar núcleo Python + host-ops nativas)
```

M1 es este propio plan más los ADR de contrato (ADR-0026/0027/0028). Las cuatro ramas de
M3–M11 son paralelas en módulos distintos; se secuencian por PR. M12 solo avanza con todas
verdes.

## Inventario: qué existe y qué falta

**Ya existe (reutilizar, no rehacer):**

| Pieza                                                              | Ruta                                                             | Cubre parcialmente |
| ------------------------------------------------------------------ | ---------------------------------------------------------------- | ------------------ |
| Journal + doble versión + `renameat2` + recuperación               | `runtime/src/activation.rs`                                      | #163               |
| Fetch con SHA256SUMS + `gh attestation verify` + extracción segura | `runtime/src/release.rs`                                         | #162               |
| Instalación atómica + alias + import legacy + reject_downgrade     | `runtime/src/release.rs`                                         | #161, #166         |
| Doctor con JSON por arnés                                          | `runtime/src/doctor.rs` (+ `config.rs`, `native.rs`)             | #164               |
| Índice generado/validado                                           | `runtime/src/catalog.rs`                                         | #167               |
| Supervisión de Grok nativa                                         | `runtime/src/native_adapter.rs`                                  | #170               |
| CLI con dispatch y fallback `MR_CORE=py`                           | `runtime/src/bin/mr.rs`                                          | #161               |
| Ejecución registrada                                               | `runtime/src/registered.rs`                                      | #171 host-ops      |
| Tests                                                              | `runtime/tests/*.rs`, `tools/harness/tests/*`, `scripts/tests/*` | base               |

**Falta (construir en M2–M12):** subcomando `uninstall` y alias `update`; shims de los 7
entrypoints legacy; `verify-release` único en todos los caminos; test de interrupción;
doctor único (retirar `doctor.py` y `packaging/arch/doctor.sh`); manifiesto por archivo +
`repair`; delta + migraciones + canales; `skills/registry.yaml`; `agents/` con 6 perfiles;
empaquetado de skills sin symlinks; adaptadores Rust codex/opencode; ejecución nativa de
host-ops/publicación.

**Dato clave (#179):** hoy `scripts/bootstrap.sh` necesita `python3`+`uv` para enlazar el
arnés. M2+M11 deben eliminarlo para que la ruta nativa cubra runtime + enlace sin Python.

## Fases

### M2 — #161 CLI único `mr install/update/doctor/uninstall` + shims

- **Objetivo:** unificar `machineroom`, `machineroom-install`, `scripts/install.sh`,
  `install-cursor.sh`, `install-opencode.sh`, `bootstrap.sh` y `runtime-sync.sh` en
  subcomandos de `mr`; delegar el enlace en adaptadores (M11). Shims deprecated que
  imprimen el comando nuevo y salen con código 2.
- **Criterios de aceptación:** `mr install --harness grok-build|codex|opencode [--user|--repo DIR]`
  funciona desde checkout y desde release; los shims redirigen; `mr --help` es la única
  doc de comandos necesaria.
- **Archivos afectados:** `runtime/src/bin/mr.rs`, `runtime/src/release.rs`, nuevos shims
  en `scripts/`, raíz.
- **Tests:** e2e de instalación de los 3 arneses; test de shims (exit 2 + mensaje).

### M3 — #162 verificar checksum y atestación fail-closed

- **Objetivo:** `verify-release` único usado por todos los caminos de instalación;
  descargar artefacto + `machineroom.lock`/checksum + atestación; verificar antes de tocar
  disco; abortar sin estado parcial; registrar digest verificado en manifiesto.
- **Criterios de aceptación:** instalar con checksum manipulado falla sin dejar archivos;
  atestación inválida falla; digest queda registrado y `mr doctor` lo revalida.
- **Archivos afectados:** `runtime/src/release.rs`, `runtime/src/lib.rs` (verify_release),
  `scripts/bootstrap.sh` (pasa a delegar).
- **Tests:** fixture de release con digest corrupto; sin estado residual.

### M4 — #163 rollback atómico obligatorio + test de interrupción

- **Objetivo:** consolidar `activation.rs` (journal + doble versión + recuperación) como
  comportamiento obligatorio de todo camino install/update, no solo del nativo.
- **Criterios de aceptación:** test de interrupción en CI (kill durante activación →
  versión anterior operativa); `mr rollback` restaura versión anterior con su manifiesto;
  nunca queda un `current` a medias.
- **Archivos afectados:** `runtime/src/activation.rs`, `runtime/src/release.rs`,
  `runtime/tests/install.rs` (nuevo test de interrupción).
- **Tests:** kill a mitad de activación; rollback con manifiesto; recuperación tras
  interrupción.

### M5 — #164 doctor unificado como única fuente de salud

- **Objetivo:** unificar `doctor.rs`, `doctor.py` y `packaging/arch/doctor.sh` en un solo
  doctor Rust con JSON estable: versión, digest verificado, enlaces por arnés, catálogo con
  versiones, config de usuario intacta, desviaciones con severidad. No repara (→ M6).
- **Criterios de aceptación:** `mr doctor --json` en instalación sana → exit 0 con esquema
  estable; instalación rota → exit distinto de 0 listando cada desviación; un único código.
- **Archivos afectados:** `runtime/src/doctor.rs`, `runtime/src/doctor/*`; retirar
  `tools/harness/doctor.py` y `packaging/arch/doctor.sh` (sus tests se portan).
- **Tests:** portar `tools/harness/tests/test_doctor.py` a Rust; esquema congelado.

### M6 — #165 autorreparación `diagnose → repair → verify`

- **Objetivo:** manifiesto de instalación con digest por archivo; `diagnose` compara runtime
  instalado vs release y enumera desviaciones; `repair` reinstala solo lo desviado desde la
  release verificada (M3), preservando `~/.machineroom` del usuario, `.machineroom/project.yaml`
  y `status.yaml` del proyecto; `verify` es la postvalidación (exit 0 solo si todo pasa).
  Añadir `mr repair --dry-run`.
- **Criterios de aceptación:** corromper un archivo de skill → `diagnose` lo detecta,
  `repair` lo restaura y la config de usuario queda intacta; `repair --dry-run` no escribe.
- **Archivos afectados:** `runtime/src/release.rs`, `runtime/src/doctor.rs` (manifiesto por
  archivo), nuevo `runtime/src/repair.rs`.
- **Tests:** corrupción/reparación automatizada; dry-run sin escritura.

### M7 — #166 autoactualización (delta, migraciones, canales)

- **Objetivo:** `mr update` / `runtime-sync --latest`: comprobar última release del canal
  (stable, opcional beta), comparar digests por archivo con lo instalado (D2), descargar y
  verificar solo lo cambiado (M3), ejecutar migraciones versionadas, dejar rollback (M4).
  Modos `check` (solo avisa), `apply`, `auto` (ventana de mantenimiento configurable). No
  degradar sin `--allow-downgrade`.
- **Criterios de aceptación:** `mr update --check` no escribe; actualización en versión
  actual no hace nada; migración deja estado en nuevo formato y `mr doctor` pasa; downgrade
  accidental imposible sin flag.
- **Archivos afectados:** `runtime/src/release.rs`, nuevo `runtime/src/migrations.rs`.
- **Tests:** delta solo descarga lo cambiado; migración idempotente; guard de downgrade.

### M8 — #167 registro único de skills

- **Objetivo:** `skills/registry.yaml` generado desde frontmatter como fuente única, del que
  se derivan índice JSON, docs y paquetes por arnés. Cada skill: name, `version` SemVer
  propia, description, domain, type, compatibility. Índice commiteado se regenera en CI y no
  se edita a mano.
- **Criterios de aceptación:** una sola fuente; índice generado coincide con commiteado (CI);
  añadir una skill es carpeta + frontmatter + regenerar.
- **Archivos afectados:** `skills/registry.yaml` (nuevo), `runtime/src/catalog.rs`,
  `tools/skill-index/generate.py` (retirado o delegado), CI de regeneración.
- **Tests:** gate de regeneración en `ci-gate`; detección de deriva.

### M9 — #168 registro único de perfiles de agente

- **Objetivo:** `agents/` con un archivo por perfil (orchestrator, reviewer, programmer,
  planner, verifier, worker), cada uno con role, read/write scope, skills permitidas y
  criterios de handoff; de ahí se generan los agentes por arnés. Orchestrator delega y nunca
  implementa; reviewer verifica y nunca implementa; programmer implementa un único paquete.
- **Criterios de aceptación:** 6 perfiles en un solo lugar; cada arnés recibe los mismos
  perfiles generados; test valida que ningún implementador puede publicar/mergear y que el
  reviewer es solo lectura.
- **Archivos afectados:** `agents/` (nuevo), `.cursor/agents/` (pasa a generado),
  `runtime/src/` (generación).
- **Tests:** enforcement de perfiles; generación idempotente.

### M10 — #169 skills como artefactos versionados

- **Objetivo:** sustituir `scripts/package-standalone-skill.sh` y los symlinks de
  `scripts/lib/link-skills.sh` por empaquetado en el monolito: cada skill se publica con
  `SKILL.md` + `references/` + `scripts/` + `evals/` como artefacto con digest, versionado
  junto al monolito. La instalación materializa paquetes, no symlinks.
- **Criterios de aceptación:** `mr install` no crea symlinks al checkout; cada skill
  instalada tiene digest verificable con `mr doctor`; desinstalar una skill no deja restos.
- **Archivos afectados:** `runtime/src/` (empaquetado), `scripts/package-standalone-skill.sh`
  y `scripts/lib/link-skills.sh` (retirados), manifiesto de instalación.
- **Tests:** materialización sin symlinks; digest por skill; uninstall limpio.

### M11 — #170 adaptadores de arnés nativos; retirar `tools/harness/*.py`

- **Objetivo:** sustituir `tools/harness/{grok,codex,opencode,cursor,cursor_install}.py`,
  `installer.py` y `scripts/install-{cursor,opencode}.sh` por adaptadores Rust: cada uno
  conoce su layout destino (`.cursor/` con skills+agents+hooks+rules; `.codex/` y
  `.opencode/` solo skills), genera configuración desde el registro único (M8/M9) y registra
  lo instalado en manifiesto para repair/uninstall. Mantener la matriz de
  `docs/harness-setup.md` como test.
- **Criterios de aceptación:** instalar los 3 arneses desde el monolito y que
  `mr doctor --harness all` pase; eliminar código Python de arneses sin perder tests de
  comportamiento (portar a Rust o a tests e2e de instalación).
- **Archivos afectados:** `runtime/src/` (adaptadores), `tools/harness/*` (retirados),
  `scripts/install-*.sh` (retirados), `scripts/bootstrap.sh` (pasa a shim).
- **Tests:** portar `tools/harness/tests/*`; e2e de instalación por arnés; cierra #179.

### M12 — #171 retirar núcleo Python + host-ops nativas

- **Objetivo:** cerrar la matriz por subcomando (plan, run, install, doctor, validate,
  promote, init, …) con paridad de resultados, códigos de salida y efectos; retirar
  `MR_CORE=py` subcomando a subcomando solo con fila verde en CI durante una release
  completa. Además (D5): hacer ejecutables en el núcleo nativo las operaciones de host y
  publicación hoy descritas pero bloqueadas por `mr plan-operation` (mecanismo ya en
  `runtime/src/registered.rs`), cerrando la fila de paridad que el README admite pendiente.
- **Criterios de aceptación:** matriz de paridad publicada y verde; `MR_CORE` deja de existir;
  ningún test depende del núcleo Python salvo los marcados de compatibilidad; host-ops
  ejecutables en núcleo nativo con evidencia real (no `not_run`).
- **Archivos afectados:** `runtime/src/bin/mr.rs` (eliminar `match MR_CORE` y `python()`),
  wrappers raíz, `docs/architecture/mr-core-parity.md`, `runtime/src/registered.rs` (host-ops).
- **Tests:** matriz de paridad en CI; smoke post-release sin Python.
- **Riesgo:** la superficie host/publicación puede exceder un PR; en ese caso escindir en
  issue propia (p. ej. #172) antes de implementar.

## Contratos / CLI objetivo de `mr`

| Comando                                                                                            | Flags clave                                                                                                                | Exit       | Notas                            |
| -------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ---------- | -------------------------------- |
| `mr install`                                                                                       | `--version\|--source\|--latest`, `--harness all\|grok-build\|codex\|opencode`, `--user\|--repo DIR`, `--dry-run`, `--json` | 0/1/2/3    | runtime + enlace                 |
| `mr update`                                                                                        | `--check\|--apply\|--auto`, `--channel stable\|beta`, `--allow-downgrade`, `--maintenance-window`                          | 0/1        | alias de `runtime-sync --latest` |
| `mr uninstall`                                                                                     | `--harness`, `--user\|--repo`, `--dry-run`, `--json`                                                                       | 0/1/2      | solo lo registrado               |
| `mr doctor`                                                                                        | `--harness`, `--source`, `--target`, `--native`, `--full`, `--json`                                                        | 0/1/3      | solo diagnostica                 |
| `mr diagnose` / `mr repair` / `mr verify`                                                          | `--repo`, `--harness`, `--source`, `--dry-run` (repair), `--json`                                                          | 0/1        | autorreparación                  |
| `mr rollback`                                                                                      | `--runtime DIR`, `--json`                                                                                                  | 0/1        | doble versión                    |
| `mr validate`                                                                                      | `--release DIR\|--development\|--check-index`, `--json`                                                                    | 0/1        | inventario/catálogo              |
| `mr status` / `mr plan` / `mr run` / `mr promote` / `mr review` / `mr route` / `mr plan-operation` | —                                                                                                                          | ver actual | sin cambios de contrato          |

Códigos de salida: `0` ok · `1` fallo operativo · `2` uso incorrecto y shims deprecated ·
`3` fuera de catálogo / not-ready. Todo reporte JSON lleva `schema_version` versionado; el
esquema del doctor se congela en M5 como contrato testeado.

Shims (una release, exit 2): `machineroom`, `machineroom-install`, `scripts/install.sh`,
`scripts/install-cursor.sh`, `scripts/install-opencode.sh`, `scripts/bootstrap.sh`,
`scripts/runtime-sync.sh`.

## Estrategia de migración y compatibilidad

- Coexistencia dirigida: shims conviven una release (v11); se retiran en la siguiente major.
- Paridad por subcomando (M12): cierre fila a fila en `mr-core-parity.md`; eliminación de la
  rama Python solo con fila verde en CI durante release completa.
- Bootstrap/smoke post-release: la ruta nativa cubre runtime + enlace de arnés sin
  `python3`/`uv` (cierra #179).
- Sin pérdida de configuración: `repair`/`update` nunca tocan `~/.machineroom` del usuario
  ni `.machineroom/project.yaml`/`status.yaml` del proyecto.

## Formato de artefactos

- **Registro de skills:** `skills/registry.yaml` (generado) como fuente única;
  `skill-index.json` + tabla README/TAXONOMY regenerados en CI.
- **Paquete de skill:** `SKILL.md` + `references/` + `scripts/` + `evals/` con digest por
  archivo (`{path, sha256, mode}`).
- **Payload de release:** `machineroom-<version>.tar.gz` + `SHA256SUMS` + atestación;
  `machineroom.lock` con inventario `{schema_version:1, files:{path:[mode,sha256]}}`.
- **Manifiesto de instalación:** `.runtime-manifest.json` (schema_version, version, digest
  global, digest por archivo, origin) + manifiesto por arnés.
- **Perfiles de agente:** `agents/` con 6 archivos (orchestrator, reviewer, programmer,
  planner, verifier, worker).

## Plan de pruebas

- **Unit (Rust):** verify-release, rollback/recovery, doctor schema, registry, packaging,
  adapters (portar `tools/harness/tests/*`).
- **Integración/e2e:** instalación de los 3 arneses desde checkout y release; `doctor
--harness all` verde; `uninstall` sin restos.
- **Corrupción/reparación:** corromper skill → diagnose/repair; dry-run sin escritura.
- **Rollback/update:** kill a mitad de activación; `update --check` no escribe; downgrade
  bloqueado; migración deja `doctor` verde.
- **Matriz SO × arnés:** `arch-canary` + `reusable-rust.yml`; proveedores externos con modelo
  solo validados en layout/protocolo sin credenciales.
- Regla: tests reales; `blocked`/`not_applicable`/`not_run` con motivo, nunca skip promovido.

## ADRs y documentos

- **ADR-0026** — Contrato del binario único `mr` (subcomandos, exit codes, JSON estable, shims).
- **ADR-0027** — Formato de artefacto de skills (`registry.yaml` + paquete + digests).
- **ADR-0028** — Migraciones de estado versionadas (`project.yaml`/`status.yaml`/manifiesto).
- **Actualizar:** ADR-0025 → Superseded al cerrar #171; ADR-0022 y ADR-0024 referenciadas.
- **Docs:** `README.md`, `docs/harness-setup.md`, `docs/harness-integration.md`,
  `docs/architecture/mr-core-parity.md`, `docs/GLOSARIO.md` (registro único, artefacto
  versionado, shim, migración de estado).

## Riesgos y decisiones abiertas

- **M12 host-ops:** alcance ampliado por D5; puede requerir escisión en issue propia si
  excede un PR.
- **M7 migraciones:** la mayor novedad estructural; riesgo de romper `project.yaml`/`status.yaml`
  de proyectos existentes si no son idempotentes.
- **M4 test de interrupción:** puede ser flaky en CI; aislar con timeout acotado y retry con motivo.
- **M11 port de tests:** riesgo de perder cobertura de comportamiento; portar 1:1 y comparar.
- **Publicación/tag y `.github/**`:** requieren autorización explícita; no se tocan en el plan.

## Estado de ejecución

Fases M1–M12 integradas en `plan/v11-monolito-rust-mr` con PR de tarea, squash y
`ci-gate` verde. Fecha de integración: 2026-12-10.

| Fase | Issue                                                                   | PR                                                                    | Resultado | Notas                                                                                           |
| ---- | ----------------------------------------------------------------------- | --------------------------------------------------------------------- | --------- | ----------------------------------------------------------------------------------------------- |
| M1   | [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160) | [#181](https://github.com/Soluciones-Alexendros/machineroom/pull/181) | mergeada  | Plan canónico y ADR-0026/0027/0028.                                                             |
| M2   | [#161](https://github.com/Soluciones-Alexendros/machineroom/issues/161) | [#184](https://github.com/Soluciones-Alexendros/machineroom/pull/184) | mergeada  | CLI `mr install/update/uninstall` y siete shims con aviso + delegación.                         |
| M3   | [#162](https://github.com/Soluciones-Alexendros/machineroom/issues/162) | [#186](https://github.com/Soluciones-Alexendros/machineroom/pull/186) | mergeada  | Verificador único fail-closed (checksum, atestación, inventario).                               |
| M4   | [#163](https://github.com/Soluciones-Alexendros/machineroom/issues/163) | [#188](https://github.com/Soluciones-Alexendros/machineroom/pull/188) | mergeada  | Rollback atómico obligatorio y test de interrupción.                                            |
| M5   | [#164](https://github.com/Soluciones-Alexendros/machineroom/issues/164) | [#185](https://github.com/Soluciones-Alexendros/machineroom/pull/185) | mergeada  | `mr doctor` único con esquema congelado.                                                        |
| M6   | [#165](https://github.com/Soluciones-Alexendros/machineroom/issues/165) | [#187](https://github.com/Soluciones-Alexendros/machineroom/pull/187) | mergeada  | `diagnose → repair → verify` con manifiesto por archivo.                                        |
| M7   | [#166](https://github.com/Soluciones-Alexendros/machineroom/issues/166) | [#190](https://github.com/Soluciones-Alexendros/machineroom/pull/190) | mergeada  | `mr update`: delta por digest, migraciones versionadas y canales `stable`/`beta`.               |
| M8   | [#167](https://github.com/Soluciones-Alexendros/machineroom/issues/167) | [#183](https://github.com/Soluciones-Alexendros/machineroom/pull/183) | mergeada  | `skills/registry.yaml` generado; índice y tablas derivados.                                     |
| M9   | [#168](https://github.com/Soluciones-Alexendros/machineroom/issues/168) | [#182](https://github.com/Soluciones-Alexendros/machineroom/pull/182) | mergeada  | seis perfiles de agente en `agents/`, generados a los arneses.                                  |
| M10  | [#169](https://github.com/Soluciones-Alexendros/machineroom/issues/169) | [#189](https://github.com/Soluciones-Alexendros/machineroom/pull/189) | mergeada  | Artefactos de skill reproducibles (`mr package`); sin symlinks al checkout.                     |
| M11  | [#170](https://github.com/Soluciones-Alexendros/machineroom/issues/170) | [#191](https://github.com/Soluciones-Alexendros/machineroom/pull/191) | mergeada  | Adaptadores nativos (Grok Build, Codex, OpenCode); cierra #179.                                 |
| M12  | [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171) | [#192](https://github.com/Soluciones-Alexendros/machineroom/pull/192) | mergeada  | Retirada parcial de `MR_CORE` y host-ops nativas; el cierre de #171 queda pendiente de release. |

**Desviación respecto al objetivo.** `MR_CORE` no desaparece en M12: sigue vigente solo en
`mr run PLAN` y las host-ops que exigen host físico siguen bloqueadas con motivo. La
condición de cierre y el estado fila a fila están en
[`mr-core-parity.md`](../docs/architecture/mr-core-parity.md) y
[ADR-0025](../docs/architecture/decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md).

Fuera de la secuencia M1–M12, la rama de plan recibió **M14 (#193)**: clasificó las
host-ops restantes y ejecutó nativamente `clean_package_cache`, `clean_journal`,
`clean_orphans` y `clean_needrestart` sobre entornos inyectados y confinados a
`MR_HOST_ROOT`.

### Deuda residual

- **#171 — cierre de la retirada del núcleo Python.** Falta retirar `MR_CORE=py` de
  `mr run PLAN`, dar generador nativo a las rutinas `diagnosticar`/`auditar` (existe
  `runtime/src/native_audit.rs`, aún sin enlazar en `lib.rs`) y resolver las operaciones
  que reescriben el host físico (`update_firmware`, `restore_snapshot`, `apply_hardening`,
  `install`) más la rutina compuesta `clean_routine`. El shim
  `tools/harness/installer_cli.py` sigue vivo porque `distro-smoke` lo invoca desde un
  checkout sin binario Rust y `.github/**` queda fuera de este incremento.
- **#175 — matriz e2e de instalación (SO × arnés)** con rollback, repair y update.
- **#172 — instalación en un solo comando documentada en un único lugar.**
- **#173 — SemVer, changelog automatizado y circuito único de release** (prerrequisito
  para publicar v11.0.0).
- **#174 — valorar NPM como canal de distribución** además de GitHub Releases.

**Publicación pendiente de autorización del operador:** PR del plan hacia `main`, tag
`v11.0.0` y release. Este milestone solo deja integrada la rama de plan.
