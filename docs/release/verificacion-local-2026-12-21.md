# Verificación local completa — 21 de diciembre de 2026

Este informe recoge una pasada de todas las pruebas y verificaciones locales de machineroom sobre el checkout en `586810e` (rama `claude/project-thread-lf5v75`, `package.json` 12.8.0). La pasada no cambió código. Se ejecutó en un portátil con Omarchy (Linux 7.3.8, Hyprland sobre Wayland). Este documento está pensado para que lo revise otra persona o agente: cada resultado indica el comando exacto, y cada fallo, su causa comprobada.

## Resumen ejecutivo

- **El código está en verde.** Pasan `make validate`, `make test` (884 pruebas), `make smoke`, mypy estricto, prettier, `make e2e-orchestration` (incluido Cursor real), `cargo fmt`, `cargo clippy -D warnings`, `cargo test` del runtime (202 pruebas y 2 ignoradas con motivo), `cargo audit`, `zizmor` y la batería de Omarchy en todas las etapas que se pudieron ejecutar.
- **Los fallos de Grok Build, OpenCode y `panel-desktop` vienen del host, no del código.** Las pruebas crean un `HOME` desechable. En él, los shims de mise para `grok` y `python3` no encuentran su configuración: `grok` entra en recursión y `python3` rechaza `~/.config/mise/config.toml` por no ser de confianza. Con los binarios reales delante en el `PATH`, las tres pruebas pasan (ver [Causa de los fallos con mise](#causa-de-los-fallos-con-mise)).
- **Quedan dos carriles en `not_run`, sin contarlos como PASS:** Codex (no hay binario `codex` en el `PATH`) y `private_denylist` (falta su configuración local, `CONFIG_MISSING`).
- **La instalación real de esta máquina no está sana** (`mr doctor` de la etapa `installed`). Es un problema del estado del host, no del checkout. No se reparó porque reinstalar toca la configuración del operador (ver [Instalación real del host](#instalación-real-del-host)).

## Entorno

| Herramienta | Versión                                         |
| ----------- | ----------------------------------------------- |
| uv          | 0.13.12                                         |
| cargo/rustc | 1.99.1                                          |
| node        | v26.15.1                                        |
| python3     | 3.15.3 (mise)                                   |
| mise        | 2026.12.12                                      |
| grok        | 2.0.25 (wrapper `omarchy-agent-account-exec`)   |
| opencode    | v2.6.5 (`/usr/bin/opencode`)                    |
| zizmor      | 1.31.1                                          |
| cargo-audit | 0.22.1                                          |
| playwright  | 1.66.1 (instalado aparte; ver `panel-frontend`) |

## Carriles del repositorio

Son las etapas de `make readiness`, lanzadas una a una para que un fallo no oculte los siguientes, más los pasos de CI que se pueden reproducir en local.

| Comando                                                    | Resultado      | Detalle                                                                                                                       |
| ---------------------------------------------------------- | -------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `make validate`                                            | pass           | Etapas [0] a [9]: «All checks passed»                                                                                         |
| `make test`                                                | pass           | 884 pasan                                                                                                                     |
| `make smoke`                                               | pass           | runtime 12.8.0, 18 skills                                                                                                     |
| `npm run typecheck`                                        | pass           | mypy `--strict`: sin errores en 197 ficheros                                                                                  |
| `npm run lint`                                             | pass           | prettier: todo formateado                                                                                                     |
| `make e2e-orchestration`                                   | pass           | `plan_exec` 7/7; Cursor A/B/C sin `--force`/`--yolo`                                                                          |
| `cargo fmt --all -- --check` (runtime)                     | pass           |                                                                                                                               |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass           |                                                                                                                               |
| `cargo test --workspace --locked` (runtime)                | pass           | 202 pasan, 2 `#[ignore]` con motivo (`runtime/tests/runtime.rs:349,455`)                                                      |
| `cargo audit --deny warnings`                              | pass           | 57 dependencias, sin avisos                                                                                                   |
| `zizmor --offline --min-severity=medium .github/workflows` | pass           | sin hallazgos (10 ignorados y 43 suprimidos por configuración)                                                                |
| `tools/validate/g1_run_expressions.py`                     | pass           | 0 errores                                                                                                                     |
| `scripts/preflight.sh`                                     | pass           | uv, cargo, node y gh disponibles                                                                                              |
| `tools/validate/private_denylist.py`                       | not_run        | `CONFIG_MISSING`: falta la configuración privada local                                                                        |
| `make validate-harnesses`                                  | fail           | Se detiene en Codex (exit 3); los otros dos carriles se lanzaron aparte                                                       |
| `scripts/tests/test_codex_native.sh`                       | not_run        | No hay `codex` en el `PATH`                                                                                                   |
| `scripts/tests/test_grok_native.sh`                        | fail → pass    | `grok inspect exited 1` por mise; pasa con el binario real (18 skills)                                                        |
| `scripts/tests/test_opencode_native.sh`                    | not_run → pass | Sin opt-in: `not_run`. Con `MR_OPENCODE_NATIVE_OPT_IN=1` falla por mise; con `python3` real pasa (A y B, 18 ids del catálogo) |

### Comandos descartados por no aplicar en local

- `tools/validate/ci_gate.py` sale con «REQUIRED_JOBS ausente». Agrega los resultados de los jobs de GitHub Actions, que le llegan por entorno (`.github/workflows/ci.yml:722`). Fuera de CI no tiene qué evaluar. Su lógica sí está cubierta por pytest dentro de `make test`.
- `cargo deny check` falla en licencias (51 rechazos) porque el repositorio no tiene `deny.toml` y usa la configuración por defecto, que no permite ninguna licencia. `reusable-rust.yml` ejecuta `cargo deny` solo si existe `deny.toml`, y si no, `cargo audit`, que pasa.

## Batería de Omarchy

`bash scripts/test-omarchy.sh` desde la sesión de Hyprland, sin el panel abierto. Evidencia de la pasada completa en `~/.local/state/machineroom/omarchy-tests/20261221-143111/`.

| Etapa             | Primera pasada | Repetición               | Notas                                                                                    |
| ----------------- | -------------- | ------------------------ | ---------------------------------------------------------------------------------------- |
| `deps`            | pass           |                          |                                                                                          |
| `setup`           | pass           |                          |                                                                                          |
| `static`          | pass           |                          |                                                                                          |
| `python`          | pass           |                          |                                                                                          |
| `runtime`         | pass           |                          | 202 pasan, 2 ignoradas                                                                   |
| `smoke`           | pass           |                          |                                                                                          |
| `panel-unit`      | pass           |                          | 30 pruebas                                                                               |
| `panel-frontend`  | not_run        | pass                     | Falta `playwright` global; con el módulo instalado aparte, 11/11                         |
| `payload`         | pass           |                          | Payloads A=12.8.0 y B=12.8.1                                                             |
| `single-install`  | pass           |                          |                                                                                          |
| `e2e-matrix`      | pass           |                          | grok-build, codex y opencode: install → corrupt → repair → update → rollback → uninstall |
| `claude-install`  | pass           |                          |                                                                                          |
| `coexistence`     | pass           |                          |                                                                                          |
| `native-claude`   | pass           |                          | 18 skills descubiertas por `claude --init-only`                                          |
| `native-grok`     | fail           | pass (`20261221-143409`) | Mise; pasa con el binario real                                                           |
| `native-opencode` | fail           | pass (`20261221-143409`) | Mise; pasa con `python3` real                                                            |
| `panel-build`     | pass           | pass                     | Compilación en caché                                                                     |
| `panel-desktop`   | fail           | pass (`20261221-143417`) | Mise en el paso «waybar sin cache»; con `python3` real pasan los tres bloques            |
| `installed`       | fail           | no repetido              | Estado de la instalación real; ver más abajo                                             |

Repeticiones:

```bash
# realbin/ contiene enlaces a ~/.local/share/mise/installs/{grok,python}/latest/...
PATH=<realbin>:$PATH bash scripts/test-omarchy.sh --only native-grok,native-opencode,panel-desktop
PATH=<realbin>:$PATH bash scripts/test-omarchy.sh --only panel-build,panel-desktop
# panel-frontend: playwright 1.66.1 en un directorio temporal, mismo comando que la etapa
NODE_PATH="$PWD/node_modules:<tmp>/node_modules" node --test ui/tests/*.test.mjs
```

La primera repetición de `panel-desktop` salió `not_run` porque esa etapa depende de `panel-build` y `--only` no la incluía. Se repitió con las dos.

## Causa de los fallos con mise

Las pruebas nativas y `test_panel_desktop.sh` exportan un `HOME` (y `XDG_*`) desechable para no tocar la configuración del operador. En este host, `grok` y `python3` se resuelven primero por shims de mise:

- `grok` → `~/.local/state/omarchy/agent-accounts/bin/grok` → `omarchy-agent-account-exec grok`. Con el `HOME` desechable, mise no ve la versión fijada y responde «shim fallback recursion detected for grok».
- `python3` → `~/.local/share/mise/shims/python3`. Con el `HOME` desechable, mise lee `~/.config/mise/config.toml` como no confiable y aborta.

Reproducción mínima de la primera: `HOME=$(mktemp -d) grok inspect --json` sale con 1 y el error de recursión de mise.

Con `grok` y `python3` reales delante en el `PATH`, todo pasa, así que el código del runtime no está implicado. Hay dos maneras de arreglarlo, sin aplicar:

1. **En el repositorio:** que los scripts resuelvan `grok`, `opencode` y `python3` a ruta absoluta (`command -v` o `mise which`) antes de cambiar `HOME`. Así la prueba no depende del gestor de versiones del host.
2. **En el host:** fijar `grok` en la configuración de mise y marcar la configuración como de confianza. Es un cambio de configuración del operador.

## Instalación real del host

La etapa `installed` lanza `mr doctor --harness all --user` contra `~/.local/share/machineroom/current` en modo solo lectura. Resultado: capacidades A=fail, B=fail, C=pass. El digest del runtime 12.8.0 sí verifica. Comprobaciones que fallan:

| Comprobación             | Detalle                                                                                                                                                                  | Arreglo que propone `mr doctor`         |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------- |
| `grok-build-skill-links` | `~/.cursor/skills/local-maintenance` no es un enlace simbólico                                                                                                           | Reinstalar el arnés grok-build          |
| `codex-skill-links`      | `~/.codex/skills/local-maintenance` no es un enlace simbólico                                                                                                            | Reinstalar el arnés codex               |
| `claude-code-settings`   | `~/.claude.json` cambió fuera de machineroom o se sobrescribió                                                                                                           | Reinstalar la instalación única         |
| `surface-duplicates`     | Codex ve ids duplicados: `omarchy`, `omarchy-contribute`, `omarchy-diagnose-crash`, `omarchy-make-app`, `omarchy-make-game`, `omarchy-make-plugin`, `omarchy-make-theme` | `mr surface install --surface <nombre>` |

`surface-digest` y `surface-settings` salen `not_applicable`, porque no hay ninguna superficie instalada.

`~/.cursor/skills` y `~/.codex/skills` cambiaron por última vez hoy a las 13:28:01 CET, casi una hora antes de la primera prueba de esta pasada (14:26). Las pruebas no tocaron el `HOME` real. `~/.cursor/skills` solo contiene los manifiestos de instalación, sin skills. `~/.codex/skills` contiene los enlaces de Omarchy hacia `/usr/share/omarchy/default/agents/skills/`.

No se reparó, porque reinstalar reescribe `~/.claude.json` y los directorios de los agentes. El arreglo lo decide el operador.

## Qué sigue sin verificar

- **Codex nativo** (nivel B): no hay binario `codex` en esta máquina.
- **`private_denylist`**: hace falta la configuración privada local para ejecutarlo.
- **`ci_gate.py` y `cargo llvm-cov`** (umbral de cobertura): solo tienen sentido en GitHub Actions, que no se consultó en esta pasada.

## Para la revisión

Preguntas que conviene contrastar:

1. ¿Deben los scripts de `scripts/tests/` fijar la ruta absoluta de los binarios antes de aislar `HOME`, o se documenta el requisito en `docs/pruebas-omarchy.md` § Problemas conocidos?
2. ¿Debe `make validate-harnesses` seguir con los demás carriles tras un `not_run` (exit 3), igual que hace `e2e-orchestration` con Cursor? Hoy un Codex ausente oculta los resultados de Grok y OpenCode.
3. ¿Debe la etapa `panel-frontend` aceptar un `playwright` local (por ejemplo, desde `ui/node_modules` o `NODE_PATH`) además del global?
4. ¿Es esperado que `surface-duplicates` cuente como error los enlaces de skills que instala Omarchy en `~/.codex/skills`, que machineroom no gestiona?
