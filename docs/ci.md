# CI

### Propósito de este documento

- **Objetivos:** Describir el mapa de workflows, el gate canónico (`ci-gate`), qué lanes bloquean el merge, cómo se construye y verifica una release y qué cubre la matriz e2e de instalación.
- **Estructura:** Esta meta-sección → mapa de workflows → `ci-gate` → bloqueantes e informativas → release → matriz e2e → ejecución local → pendientes.
- **Contenido a integrar según contexto:** El contrato de flota vive en [STANDARD.md](STANDARD.md) y en [ADR-0013](architecture/decisions/ADR-0013-check-unico-ci-gate.md) (check único). La instalación de arneses está en [harness-setup.md](harness-setup.md).

## Mapa de workflows

Hay once ficheros en `.github/workflows/`. Solo uno publica el estado requerido:
`ci-gate`, dentro de [`ci.yml`](../.github/workflows/ci.yml).

| Workflow                   | Disparo                                             | Papel                                                            | ¿Bloquea merge?                   |
| -------------------------- | --------------------------------------------------- | ---------------------------------------------------------------- | --------------------------------- |
| `ci.yml`                   | PR, push a `main`, manual                           | Validación del producto; contiene `ci-gate`                      | **Sí**                            |
| `release.yml`              | push a `main` y tags `v*.*.*`                       | Corte de tag, publicación, atestación, SBOM y smoke post-release | No (gobierna release)             |
| `security.yml`             | cron semanal, manual, PR sobre sus propios ficheros | Piloto de mutación (mutmut) sobre `ci_gate.py` y el router       | No                                |
| `arch-canary.yml`          | cron diario, manual                                 | Canary de Arch (paquete y latest) y apertura de issue si falla   | No                                |
| `readiness-weekly.yml`     | cron semanal (lunes), manual                        | Auditoría de readiness offline y propuestas de roadmap           | No                                |
| `reusable-python.yml`      | `workflow_call`                                     | Lanes quality/test/build/smoke de Python con `uv`                | Solo si se invoca dentro del gate |
| `reusable-node.yml`        | `workflow_call`                                     | Lanes de Node/npm                                                | Solo si se invoca dentro del gate |
| `reusable-rust.yml`        | `workflow_call`                                     | Lanes de Rust (fmt, clippy, test, build)                         | Solo si se invoca dentro del gate |
| `reusable-static.yml`      | `workflow_call`                                     | Calidad estática, tests, smoke, link-check                       | Solo si se invoca dentro del gate |
| `reusable-readiness.yml`   | `workflow_call`                                     | Auditoría de readiness reutilizable                              | Solo si se invoca dentro del gate |
| `reusable-arch-canary.yml` | `workflow_call`                                     | Canary de Arch reutilizable                                      | No                                |

Los workflows `reusable-*` no se disparan solos: siempre son llamados por un caller
(`ci.yml`, `release.yml`, `arch-canary.yml` o `readiness-weekly.yml`). Un caller fija el
reusable por SHA completa; el job `caller-reusable-path` comprueba que ese objeto existe.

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

| Bloqueante             | Qué prueba                                                                  |
| ---------------------- | --------------------------------------------------------------------------- |
| `pipeline-python`      | `uv` + pytest con umbral de cobertura (`reusable-python.yml`)               |
| `pipeline-node`        | Formato y calidad JS/npm (`reusable-node.yml`); sin tests propios           |
| `canon`                | `actionlint`, estructura de plantilla, tests y smoke del canon              |
| `caller-reusable-path` | Que el SHA fijado de `reusable-static.yml` resuelve en el remoto            |
| `gates`                | Higiene, G1, `bash -n`, shellcheck, bump de skills y `cut_tag --check-repo` |
| `zizmor`               | Auditoría offline de los propios workflows                                  |
| `private-denylist`     | Denylist privada (solo push a `main`; skip declarado en PR)                 |
| `validate`             | `run-validation.sh --skip-pytest` (catálogo, contratos, scripts)            |
| `changes`              | Filtro de rutas que alimenta `diagrams` y `readiness`                       |
| `diagrams`             | Diagramas de arquitectura cuando cambian sus fuentes                        |
| `readiness`            | Auditoría de readiness cuando cambian sus rutas                             |
| `secret-scan`          | Escaneo de secretos de `project-status`                                     |
| `license-gate`         | SBOM CycloneDX + allowlist de licencias                                     |
| `codeql`               | CodeQL (`python`, `actions`)                                                |
| `semgrep`              | Reglas `p/python` y `r/bash` con severidad ERROR                            |
| `distro-smoke`         | Ubuntu nativo, Debian 12 slim y Arch: shims e instalación mínima            |
| `runtime-rust`         | `cargo fmt`, clippy `-D warnings`, tests y build estático (`musl`)          |
| `e2e-install-matrix`   | Matriz de instalación e2e (ver más abajo)                                   |

Son informativas y no entran en `ci-gate`:

- `release.yml`: se ejecuta tras integrar en `main`; un fallo impide publicar, no impide
  mergear. Sus jobs son `publish`, `provenance` y `post-release-smoke`.
- `security.yml`: el piloto de mutación corre en PR solo cuando se tocan sus ficheros y
  siempre en el cron semanal.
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

1. `mr install --version A --source A` instala el runtime desde un payload release-shaped
   con `machineroom.lock`.
2. `mr install --harness X --repo DIR` materializa los paquetes de skill y su manifiesto,
   sin symlinks.
3. `mr doctor` pasa antes de tocar nada.
4. Se corrompe un `SKILL.md` instalado: `mr doctor` sale distinto de 0 y `mr diagnose` lo
   lista como `corrupt`.
5. `mr repair --source A --repo DIR` restaura por digest; `mr doctor` y `mr verify` vuelven
   a pasar.
6. `mr update --version B --source B --apply` sube a la versión siguiente (payload B con
   `package.json`/`Cargo.toml` incrementados y lock regenerado) sin usar red; `mr doctor`
   valida el runtime nuevo.
7. `mr rollback` vuelve a A con su manifiesto; `mr doctor` sigue pasando.
8. `mr uninstall --harness X --repo DIR` no deja ficheros, manifiestos ni restos de
   staging, y conserva el runtime compartido.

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

## Pendientes

- **Unificación de los once workflows** (segunda mitad de #175): `ci.yml` repite
  `actions/checkout` en casi todos los jobs y conviven lanes solapados entre `ci.yml` y
  los `reusable-*`. La consolidación no está en este incremento.
- **Preflight de toolchain como primer job** (E10): hoy el preflight vive dentro de
  `run-validation.sh`; elevarlo a job propio y añadirlo al gate sigue pendiente.
