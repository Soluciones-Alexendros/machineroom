# CI

### Propósito de este documento

- **Objetivos:** Describir el mapa de workflows, el gate canónico (`ci-gate`), qué lanes bloquean el merge, cómo se construye y verifica una release y qué cubre la matriz e2e de instalación.
- **Estructura:** Esta meta-sección → mapa de workflows y preflight → `ci-gate` → bloqueantes e informativas → release → matriz e2e → ejecución local → estado.
- **Contenido a integrar según contexto:** El contrato de flota vive en [STANDARD.md](STANDARD.md) y en [ADR-0013](architecture/decisions/ADR-0013-check-unico-ci-gate.md) (check único). La instalación de arneses está en [install.md](install.md).

## Mapa de workflows

Hay catorce ficheros en `.github/workflows/`. Solo uno publica el estado requerido:
`ci-gate`, dentro de [`ci.yml`](../.github/workflows/ci.yml).

| Workflow                   | Disparo                                                         | Papel                                                                | ¿Bloquea merge?                   |
| -------------------------- | --------------------------------------------------------------- | -------------------------------------------------------------------- | --------------------------------- |
| `ci.yml`                   | PR, push a `main`, manual                                       | Validación del producto; contiene `ci-gate`                          | **Sí**                            |
| `pr-title.yml`             | PR (incluida la edición del título)                             | Título Conventional Commits en segundos, sin relanzar `ci.yml`       | No                                |
| `release.yml`              | push a `main` y tags `v*.*.*`                                   | Corte de tag, publicación, atestación, SBOM y smoke post-release     | No (gobierna release)             |
| `security.yml`             | cron semanal, manual, PR sobre sus propios ficheros             | Piloto de mutación (mutmut) sobre `ci_gate.py` y el router           | No                                |
| `dependency-audit.yml`     | cron semanal, manual, PR que cambia `runtime/Cargo.{toml,lock}` | `cargo audit --deny warnings` (RustSec) sobre el runtime distribuido | No                                |
| `arch-canary.yml`          | cron diario, manual                                             | Canary de Arch (paquete y latest) y apertura de issue si falla       | No                                |
| `readiness-weekly.yml`     | cron semanal (lunes), manual                                    | Auditoría de readiness offline y propuestas de roadmap               | No                                |
| `reusable-preflight.yml`   | `workflow_call`                                                 | Preflight E10 de toolchain (`uv`, `cargo`, `node`, `gh`)             | Solo si se invoca dentro del gate |
| `reusable-python.yml`      | `workflow_call`                                                 | Lanes quality/test/build/smoke de Python con `uv`                    | Solo si se invoca dentro del gate |
| `reusable-node.yml`        | `workflow_call`                                                 | Lanes de Node/npm                                                    | Solo si se invoca dentro del gate |
| `reusable-rust.yml`        | `workflow_call`                                                 | Lanes de Rust (fmt, clippy, test, build)                             | Solo si se invoca dentro del gate |
| `reusable-static.yml`      | `workflow_call`                                                 | Calidad estática, tests, smoke, link-check                           | Solo si se invoca dentro del gate |
| `reusable-readiness.yml`   | `workflow_call`                                                 | Auditoría de readiness reutilizable                                  | Solo si se invoca dentro del gate |
| `reusable-arch-canary.yml` | `workflow_call`                                                 | Canary de Arch reutilizable                                          | No                                |

Los workflows `reusable-*` no se disparan solos: siempre son llamados por un caller
(`ci.yml`, `release.yml`, `arch-canary.yml` o `readiness-weekly.yml`). Un caller fija el
reusable por SHA completa; el job `gates` comprueba que ese objeto existe.

### Preflight E10

`preflight` es el primer job de `ci.yml` y llama a `reusable-preflight.yml`, que ejecuta
[`scripts/preflight.sh`](../scripts/preflight.sh). Falla rápido, con la remediación de
cada herramienta, antes de que un lane gaste minutos en setup. Los jobs que consumen
`uv`, `cargo`, `node` o `gh` lo declaran en `needs` y `ci-gate` lo exige.

`run-validation.sh` mantiene la misma comprobación para uso local (`make validate`); en
CI, `gates` la salta con `MR_PREFLIGHT_SKIP=1` porque el job compartido ya la hizo.

### Consolidación de lanes (#211)

La unificación no eliminó ninguna comprobación, solo checkouts y jobs redundantes:

| Antes                                                  | Ahora                                                                                      |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------ |
| `caller-reusable-path`, `gates`, `zizmor`, `validate`  | `gates` (un checkout, un `uv sync`, los mismos pasos)                                      |
| `secret-scan`, `license-gate`                          | `security` (escaneo de secretos + SBOM/licencias)                                          |
| `codeql`, `semgrep`                                    | `codeql` conserva su job id (configuración de code scanning); Semgrep vive en `security`   |
| Preflight dentro de `run-validation.sh`                | Job `preflight` compartido + script reutilizable                                           |
| `sast`                                                 | Semgrep dentro de `security` (mismo checkout que secretos y licencias, 12.2.1)             |
| `distro-smoke`, `coexistence-matrix`, `claude-install` | Pasos de `e2e-install-matrix` (12.2.1): `bash -n` por distro y el resto en `ubuntu-native` |
| Seis `cargo build` del runtime en lanes de instalación | `runtime-build` compila una vez (musl release) y sube el artefacto `mr-runtime`            |

`ci-gate` sigue siendo el único check requerido y las mismas comprobaciones siguen
bloqueando el merge.

### Caché, disparos y resúmenes (12.2.1)

- `runtime-rust` y `runtime-build` usan `Swatinem/rust-cache`. Solo `main` guarda la caché;
  los PR la restauran pero no pueden envenenarla.
- `ci.yml` ya no se dispara con `edited`: editar el título o la descripción del PR
  relanzaba (y cancelaba) todo el pipeline. `pr-title.yml` revalida el título en segundos.
  Como `ci-gate` es el único check requerido, un título roto tras el verde se ve en rojo
  pero no veta el merge salvo que se añada `Conventional Commits title` al ruleset.
- Cada run deja un resumen en la pestaña _Summary_: `ci-gate` publica la tabla
  job → resultado (bloquea, skip permitido o informativo), `runtime-build` el tamaño y el
  digest de los binarios, y cada celda de `e2e-install-matrix` qué escenarios corrieron.
  Un escenario que no aplica a la distro sale como `not_applicable`, nunca como PASS.
- Los jobs llevan nombres legibles (`name:`); los ids, que usan `needs` y `REQUIRED_JOBS`,
  no cambian salvo los fusionados.

## `ci-gate`: el único check requerido

`ci-gate` es un job de [`ci.yml`](../.github/workflows/ci.yml) que se ejecuta con
`if: always()`, recibe el JSON de `needs` y lo evalúa con
[`tools/validate/ci_gate.py`](../tools/validate/ci_gate.py). Reglas:

- `REQUIRED_JOBS` es una lista explícita: un job nuevo no cuenta hasta que aparece en
  `needs` **y** en `REQUIRED_JOBS`. Una lista vacía o ausente falla (fail-closed).
- Solo `success` (o `skipped` en `ALLOWED_SKIPS`) aprueba. `cancelled`, `failure` y
  `skipped` no permitido bloquean.
- `ALLOWED_SKIPS` depende del evento: en PR se permiten `private-denylist`, `diagrams` y
  `readiness` (filtro por rutas); en `workflow_dispatch`, solo `private-denylist`.
- La etiqueta `hold` en el PR veta el gate aunque todo lo demás esté verde.

Para añadir un lane bloqueante: crea el job, añádelo a `needs` de `ci-gate` y a
`REQUIRED_JOBS` en el mismo PR. Un job en `needs` pero fuera de `REQUIRED_JOBS` es
decorativo.

## Lanes bloqueantes e informativas

Bloquean el merge todos los jobs que evalúa `ci-gate`:

| Bloqueante           | Qué prueba                                                                                                                                                            |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `preflight`          | Toolchain E10 disponible antes de cualquier lane (`reusable-preflight.yml`)                                                                                           |
| `pipeline-python`    | `uv` + pytest con umbral de cobertura (`reusable-python.yml`)                                                                                                         |
| `pipeline-node`      | Formato y calidad JS/npm (`reusable-node.yml`); sin tests propios                                                                                                     |
| `canon`              | `actionlint`, estructura de plantilla, tests y smoke del canon                                                                                                        |
| `gates`              | Higiene, G1, `bash -n`, shellcheck, bump/cut_tag, SHA del caller, zizmor y `run-validation.sh --skip-pytest`, con los tests de shell (`bats`, instalado con `npm ci`) |
| `private-denylist`   | Denylist privada (solo push a `main`; skip declarado en PR)                                                                                                           |
| `changes`            | Filtro de rutas que alimenta `diagrams` y `readiness`                                                                                                                 |
| `diagrams`           | Diagramas de arquitectura cuando cambian sus fuentes                                                                                                                  |
| `readiness`          | Auditoría de readiness cuando cambian sus rutas                                                                                                                       |
| `security`           | Escaneo de secretos, SBOM CycloneDX con allowlist de licencias y Semgrep (`p/python`, `r/bash`, ERROR)                                                                |
| `codeql`             | CodeQL (`python`, `actions`); el id debe seguir siendo `codeql` para la configuración de code scanning                                                                |
| `runtime-rust`       | `cargo fmt`, clippy `-D warnings`, tests (incluido el ignorado de UID con `sudo`) y build estático (`musl`)                                                           |
| `runtime-build`      | Build `musl` release de `mr` y `mr-mcp`, una sola vez, como artefacto `mr-runtime` para las lanes e2e                                                                 |
| `e2e-install-matrix` | Matriz de instalación e2e, coexistencia y Claude install (ver más abajo)                                                                                              |

Son informativas y no entran en `ci-gate`:

- `release.yml`: se ejecuta tras integrar en `main`; un fallo impide publicar, no impide
  mergear. Sus jobs son `publish`, `provenance` y `post-release-smoke`.
- `security.yml`: el piloto de mutación corre en PR solo cuando se tocan sus ficheros y
  siempre en el cron semanal.
- `dependency-audit.yml`: audita `runtime/Cargo.lock` con RustSec y falla ante
  vulnerabilidades, crates unsound, unmaintained o yanked. No está en `ci.yml` a
  propósito, para que un aviso nuevo de RustSec no rompa PRs ajenos; un cambio del lock
  sí pasa por él.
- `arch-canary.yml` y `readiness-weekly.yml`: cron; abren issues o dejan artefactos.
- Los `reusable-*`: nunca se evalúan por sí solos.

## Construcción y verificación de una release

1. **Corte.** Un push a `main` ejecuta `release.yml`. El job `publish` valida con
   `skill_spec.py`, `skill_links.py` y `release_coherence.py`, y corta el tag anotado con
   `tools/version/cut_tag.py --apply` solo si `CHANGELOG.md` tiene la sección fechada de
   `package.json`. El mismo gate (`gates` → `cut_tag --check-repo`) exige que la versión
   del manifiesto esté por delante del último tag cuando el PR toca
   `.github/workflows/**` o ficheros del circuito de release.
   El detalle del circuito (readiness antes del tag, ruta idempotente para tags manuales y estado de release-please) está en [release.md](release.md).

2. **Provenance.** El job `provenance` archiva `HEAD`, añade `bin/mr`, `bin/mr-mcp` y
   `machineroom.lock`, calcula `SHA256SUMS`, firma con cosign keyless, genera SBOM y
   aplica la license gate antes de publicar los assets.
3. **Smoke post-release.** `post-release-smoke` descarga los assets publicados, verifica
   checksum, atestación y firma, e instala los tres arneses sin modelos.

Verificación manual de una release ya publicada:

```bash
tag=$(gh release view --repo Soluciones-Alexendros/machineroom --json tagName --jq .tagName)
gh release download "$tag" --repo Soluciones-Alexendros/machineroom
sha256sum -c SHA256SUMS
cosign verify-blob --bundle "machineroom-${tag#v}.tar.gz.sigstore.json" \
  --certificate-identity-regexp '^https://github.com/Soluciones-Alexendros/machineroom/' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  "machineroom-${tag#v}.tar.gz"
mr validate --release "machineroom-${tag#v}"
```

## Matriz e2e de instalación

Job `e2e-install-matrix` ([#175](https://github.com/Soluciones-Alexendros/machineroom/issues/175)).
Por cada distro y cada arnés ejecuta
[`scripts/tests/test_e2e_install_matrix.sh`](../scripts/tests/test_e2e_install_matrix.sh)
en un `HOME` limpio y desechable:

| Distro           | Ejecución                        |
| ---------------- | -------------------------------- |
| `ubuntu-native`  | Runner de GitHub, sin contenedor |
| `debian-12-slim` | `docker run` con digest fijado   |
| `archlinux`      | `docker run` con digest fijado   |

Dentro de cada celda (SO × `grok-build`/`codex`/`opencode`):

1. `mr install --version A --source A --allow-unauthenticated` instala el runtime desde un payload release-shaped
   con `machineroom.lock`.
2. `mr install --harness X --repo DIR` materializa los paquetes de skill y su manifiesto,
   sin symlinks.
3. `mr doctor` pasa antes de tocar nada.
4. Se corrompe un `SKILL.md` instalado: `mr doctor` sale distinto de 0 y `mr diagnose` lo
   lista como `corrupt`.
5. `mr repair --source A --repo DIR` restaura por digest; `mr doctor` y `mr verify` vuelven
   a pasar.
6. `mr update --version B --source B --allow-unauthenticated --apply` sube a la versión siguiente (payload B con
   `package.json`/`Cargo.toml` incrementados y lock regenerado) sin usar red; `mr doctor`
   valida el runtime nuevo.
7. `mr rollback` vuelve a A con su manifiesto; `mr doctor` sigue pasando.
8. `mr uninstall --harness X --repo DIR` no deja ficheros, manifiestos ni restos de
   staging, y conserva el runtime compartido.

En cada distro, el mismo job ejecuta además
[`scripts/tests/test_single_install.sh`](../scripts/tests/test_single_install.sh), la
instalación única de [ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md):
`mr install --harness all --user` deja el catálogo solo en `~/.claude`, OpenCode recibe agents
y MCP sin copia de skills, nada se escribe en `~/.cursor` ni `~/.agents`, y
`mr doctor --harness all --user` pasa con `opencode-single-catalog`, `opencode-mcp` y
`discovery-duplicates`. Una copia extra de `codex` debe salir como duplicado y los uninstall
deben conservar las claves ajenas de `opencode.json`. Solo necesita bash, coreutils y grep.

Todas las celdas consumen los binarios estáticos de `runtime-build`, sin recompilar. Las
celdas de contenedor ejecutan antes `bash -n` sobre `scripts/` con el bash de la distro. La
celda `ubuntu-native` añade los escenarios que antes eran jobs propios:

- `mr install --dry-run` para `grok-build`, `codex`, `opencode` y `claude-code`.
- [`test_claude_install.sh`](../scripts/tests/test_claude_install.sh): instalación Claude,
  doctor A/C, digest roto, settings ajenas y paridad `mr run` / `mr-mcp`.
- [`test_coexistence_matrix.sh`](../scripts/tests/test_coexistence_matrix.sh): `.claude` +
  `.grok` + `.cursor` a la vez, duplicado sembrado, settings ajenos y uninstall quirúrgico.

El script es fail-closed: `set -euo pipefail`, asserts sobre la salida JSON real y
códigos de salida `0` (pass), `1` (fallo) y `3` (`not_run` con motivo). Nunca convierte
una dependencia ausente en un PASS.

**Qué no cubre:**

- Descarga real desde GitHub Releases, `gh attestation verify`, cosign ni SBOM: eso vive
  en `release.yml` y `post-release-smoke`; la matriz usa payloads locales verificados.
- Windows, macOS, otras distros y contenedores sin `bash`/coreutils.
- Los binarios de los agentes (`grok`, `codex`, `opencode`) y cualquier llamada a modelos.
- Instalación a nivel de sistema (`/usr`, `/etc`) y `--user` con `XDG_CONFIG_HOME` real;
  aquí todo ocurre en `HOME` desechables.
- Interrupción de la activación (`kill` a mitad): tiene su test propio en
  `runtime/tests/install.rs`.

Ejecución local (requiere `bash`, coreutils y los payloads preparados):

```bash
bash scripts/tests/test_e2e_install_matrix.sh \
  --binaries /tmp/e2e/bin \
  --payload-a /tmp/e2e/payload-a \
  --payload-b /tmp/e2e/payload-b \
  --harness codex
```

## Estado

La consolidación de workflows y el preflight E10 se completaron en 11.3.0 (#211); 12.2.1
fusionó `sast`, `distro-smoke`, `coexistence-matrix` y `claude-install` y compila el
runtime una sola vez. No quedan lanes pendientes de unificar; cualquier lane nuevo debe entrar por `needs` y
`REQUIRED_JOBS` de `ci-gate` en el mismo PR.

## Tests Rust ignorados

`cargo test` deja sin ejecutar los tests con `#[ignore]`, y cada uno declara el motivo:

| Test                                                                | Requisito                                                                       | Dónde corre                                                                                                                                                                                                                                                                                                                                                |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `runtime.rs::mcp_rejects_connected_peer_with_different_uid`         | `sudo` sin contraseña para cambiar de UID                                       | En `runtime-rust` de `ci.yml` con `--ignored`: los runners de GitHub tienen `sudo`.                                                                                                                                                                                                                                                                        |
| `runtime.rs::registered_init_stays_in_workspace_across_cli_and_mcp` | bubblewrap, Landlock, un scope de usuario de systemd y el build estático `musl` | Solo en local: `cargo test --target x86_64-unknown-linux-musl --test runtime -- --ignored`. El invitado del sandbox no monta `/usr`, así que un binario glibc no puede ejecutarse dentro (`execvp /mr`); por eso la release es estática. Los runners no tienen scope de usuario de systemd, y esta exclusión se declara aquí en vez de contarla como PASS. |
| `registered_guest.rs` (los seis)                                    | bubblewrap con espacios de nombres de usuario sin privilegios y Landlock        | Dentro de `run-validation.sh` (paso `[8g]`), en local y en el job `gates` de la CI. Si bubblewrap no puede arrancar, el paso dice `not_run`.                                                                                                                                                                                                               |
