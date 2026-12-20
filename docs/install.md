# Instalación

### Propósito de este documento

- **Objetivos:** Ser la única fuente de los comandos de instalación: requisitos, runtime, cada arnés, verificación, actualización, rollback y desinstalación.
- **Estructura:** Esta meta-sección → qué instala → requisitos → instalación en un comando → cada arnés → verificación → actualización → rollback → desinstalación → qué no hace falta → entry points legacy.
- **Contenido a integrar según contexto:** El formato materializado (paquetes, manifiestos, digests, layouts) vive en [harness-setup.md](harness-setup.md). Ningún otro documento repite estos comandos: enlaza aquí. La matriz e2e que prueba el circuito completo está en [ci.md](ci.md#matriz-e2e-de-instalación).

## Qué instala

`mr install` hace dos cosas, en este orden, y no escribe estado de activación hasta verificar el payload:

1. **Runtime.** Materializa la release verificada en `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current` con `bin/mr`, `bin/mr-mcp` y `.runtime-manifest.json` (versión, digest del payload, procedencia y hooks absolutos). El store de activación adyacente (`.activation-current`) retiene dos releases para [rollback](#rollback) y un journal write-ahead: una instalación interrumpida recupera la versión anterior. `~/.machineroom` es un symlink de compatibilidad que apunta al runtime activo; no es el runtime.
2. **Arneses.** Materializa un paquete de skill por cada skill del catálogo, como directorio real con `.machineroom-skill.json` (digest y `sha256`/modo por archivo), y un `.machineroom-install.json` en la raíz del arnés. No hay symlinks al checkout.

## Requisitos

| Necesario        | Para qué                                                                 |
| ---------------- | ------------------------------------------------------------------------ |
| Linux x86_64     | La release es `x86_64-unknown-linux-musl`: binario estático.             |
| `gh` autenticado | Descargar la release y ejecutar `gh attestation verify`.                 |
| `sha256sum`      | Comprobar el archivo contra `SHA256SUMS` antes de extraerlo (coreutils). |
| `tar` y `gzip`   | Extraer `machineroom-<versión>.tar.gz` para obtener el `mr` inicial.     |

No hay builds para ARM ni macOS: es un límite aceptado en
[ADR-0030](architecture/decisions/ADR-0030-canal-distribucion-github-releases.md).
Sin red ni `gh` puedes instalar desde un payload local con `--source DIR` (ver
[instalación desde un payload local](#instalación-desde-un-payload-local)).

## Instalación en un comando

En una máquina limpia el único paso previo es obtener el `mr` que trae la propia release.
El bloque verifica el archivo **antes** de extraerlo o ejecutar nada de él, y después ese
`mr` instala el runtime y el arnés del proyecto con su propia verificación:

```bash
(
  set -euo pipefail
  repo=Soluciones-Alexendros/machineroom
  tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
  version=${tag#v}
  work=$(mktemp -d)
  archive="$work/machineroom-$version.tar.gz"
  gh release download "v$version" --repo "$repo" \
    --pattern "machineroom-$version.tar.gz" --pattern SHA256SUMS --dir "$work"
  (cd "$work" && sha256sum --check --strict --ignore-missing SHA256SUMS)
  gh attestation verify "$archive" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/release.yml"
  tar -xzf "$archive" -C "$work"
  "$work/machineroom-$version/bin/mr" install --version "$version" \
    --harness codex --repo ~/Work/mi-proyecto --verify
)
```

Qué hace cada paso:

1. `gh release view` resuelve el tag publicado más reciente.
2. `mktemp -d` crea un directorio privado y nuevo: nada sembrado de antes puede colarse.
3. `gh release download` trae el archivo con su nombre exacto y su `SHA256SUMS`.
4. `sha256sum --check` comprueba el archivo; `gh attestation verify` exige que lo firmara
   el workflow de release de este repositorio. Si cualquiera falla, el bloque se detiene
   sin extraer ni ejecutar nada.
5. `tar` extrae el payload ya verificado; `bin/mr` es el runtime de esa release.
6. `mr install` descarga la release otra vez, repite checksum y atestación, comprueba el
   inventario `machineroom.lock`, extrae con límites de tamaño y rutas, activa el runtime
   de forma atómica y materializa los paquetes del arnés.

El paréntesis aísla `set -euo pipefail` en un subshell: un fallo detiene el bloque sin
cerrar tu terminal. La CI ejecuta este mismo bloque, extraído de este documento, con un
`gh` simulado (`scripts/tests/test_install_snippet.sh`) y contra la release publicada
(smoke post-release de `release.yml`).

Sustituye `codex` por `grok-build`, `opencode` o `claude-code`, o usa `--harness all` para la
[instalación única](#instalación-única-para-los-tres-agentes) de Claude Code, Grok Build y OpenCode.
`--verify` convierte la instalación en su propio gate: sale distinto de 0 si algún digest
no coincide. Otras opciones: `--dry-run` preflight sin escribir, `--components skills|full`
(`full` para `grok-build` y `claude-code`, y es su valor por defecto) y `--repo DIR` para el proyecto
consumidor. `--repo` y `--user` exigen `--harness`.

`mr install` sin `--harness` instala solo el runtime. Sin `--version` resuelve la última
release del canal `stable`.

### Instalación desde un payload local

`--source DIR` instala desde un árbol con forma de release, útil sin red o para probar un
payload antes de publicarlo. Si junto al árbol están `machineroom-<versión>.tar.gz` y
`SHA256SUMS` (por ejemplo, el directorio donde descargaste y extrajiste la release), `mr`
los autentica con checksum y atestación como en una descarga:

```bash
mr install --source "$work/machineroom-<versión>" --harness codex --repo ~/Work/mi-proyecto --verify
```

Sin ese artefacto el árbol no está autenticado y `mr install` falla cerrado. Para instalar
a propósito un payload propio (pruebas, una build local) hay que pedirlo con
`--allow-unauthenticated`:

```bash
mr install --source ./machineroom-<versión> --allow-unauthenticated --harness codex --repo ~/Work/mi-proyecto
```

Entonces `mr` solo comprueba el árbol contra su propio `machineroom.lock`, registra
`verified.source = "local-unauthenticated"` y un `origin` `local-unauthenticated:<versión>`
en el manifiesto, y `mr doctor --fast` lo avisa en `warnings`. Un árbol local más antiguo
que el runtime activo se rechaza salvo con `--allow-downgrade`.

El árbol debe tener forma de release: `package.json` con la versión, `skills/`, `.cursor/`,
`tools/execution/` y `machineroom.lock`; `bin/mr` y `bin/mr-mcp` si quieres que el runtime
instalado traiga los binarios. Un `git archive` del checkout más `bin/` y el lock generado
sirve como payload. No se acepta un checkout con `.git`, y sin `--version` se usa la
versión de `package.json`.

## Instalación única para los tres agentes

```bash
mr install --harness all --user
mr doctor --harness all --user --source "${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current"
```

`--harness all` instala el catálogo **una sola vez**, en `~/.claude` (o `<repo>/.claude` con
`--repo`), con skills, agents, MCP y hooks. OpenCode recibe solo sus perfiles de agente y el MCP
(`--components config`) porque ya lee `.claude/skills`, y el terminal de Grok Build lee el
árbol de Claude Code sin nada más. Si OpenCode tenía skills de una instalación anterior,
`mr install` las retira. La decisión y sus fuentes están en
[ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md).

`grok-build` (`.cursor`, la app de escritorio de Grok Build) y `codex` (`.agents`) no entran
en `all`. Si venías de una instalación con los cuatro arneses, retíralos para que ningún
cliente cargue las skills dos veces; `mr doctor` lo avisa con `discovery-duplicates`:

```bash
mr uninstall --harness grok-build --user
mr uninstall --harness codex --user
```

## Instalación de cada arnés

Proyecto (escribe solo dentro del repo):

```bash
mr install --harness grok-build --repo ~/Work/mi-proyecto
mr install --harness codex --repo ~/Work/mi-proyecto
mr install --harness opencode --repo ~/Work/mi-proyecto
mr install --harness claude-code --repo ~/Work/mi-proyecto
```

Usuario (única ruta que escribe en `$HOME`):

```bash
mr install --harness grok-build --user
mr install --harness codex --user
mr install --harness opencode --user
mr install --harness claude-code --user
```

| Arnés       | Destino de proyecto | Destino de usuario                           | Componentes                                                   |
| ----------- | ------------------- | -------------------------------------------- | ------------------------------------------------------------- |
| Grok Build  | `<repo>/.cursor`    | `~/.cursor`                                  | skills, agents, hooks, rules (`--user` sin rule)              |
| Codex CLI   | `<repo>/.agents`    | `~/.agents`                                  | skills                                                        |
| OpenCode    | `<repo>/.opencode`  | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills, agents, MCP (`config`: agents y MCP)                  |
| Claude Code | `<repo>/.claude`    | `~/.claude`                                  | skills, agents, rule (`--user` sin rule), MCP, hooks (`full`) |

El detalle de componentes, manifiestos y migración de `~/.codex/skills` está en
[harness-setup.md](harness-setup.md).

Convivencia de superficies (no sustituye a `mr install`):

```bash
mr surface install --surface claude-code --repo ~/Work/mi-proyecto --source ~/.local/share/machineroom/current
mr surface install --surface grok-tui --repo ~/Work/mi-proyecto --source ~/.local/share/machineroom/current
mr surface uninstall --surface grok-tui --repo ~/Work/mi-proyecto
```

`grok-build` sigue instalándose en `.cursor`. `mr surface` materializa el árbol renderizado de una superficie, fusiona solo las claves MCP registradas y aborta si esa clave ya existe con otro valor.

## Verificación

```bash
RUNTIME="${XDG_DATA_HOME:-$HOME/.local/share}/machineroom"
mr doctor --fast --runtime "$RUNTIME/current"
mr doctor --harness codex --target ~/Work/mi-proyecto --source "$RUNTIME/current"
mr doctor --harness claude-code --target ~/Work/mi-proyecto --source "$RUNTIME/current"
mr doctor --harness all --user --source "$RUNTIME/current"
mr verify --repo ~/Work/mi-proyecto
```

- `mr doctor --fast` revalida el payload del runtime instalado sin red.
- `mr doctor --harness <nombre>` compara el manifiesto y cada digest del arnés.
  En `claude-code` también falla si el merge pisó settings ajenas. `--native` añade
  el descubrimiento del binario `claude`; sin ese binario el nivel B es `not_run`.
  `--source` apunta al runtime instalado (de donde salieron los paquetes); sin él, `mr`
  valida el `--target` como si fuera un checkout y un proyecto consumidor falla por no
  tener `package.json` ni `skills/registry.yaml` propios.
- `mr doctor --user` revisa los destinos de `mr install --user` (`~/.claude`, `~/.cursor`,
  `~/.agents` y `${XDG_CONFIG_HOME:-$HOME/.config}/opencode`) en lugar de `<target>/.<arnés>`.
  Sin `--user`, `mr doctor` mira el proyecto del directorio actual y no ve una instalación de usuario.
- `mr doctor --harness all` comprueba además `opencode-single-catalog`, `opencode-mcp` (un OpenCode `config`
  exige el catálogo de `claude-code`) y avisa con `discovery-duplicates` si un cliente ve una
  skill en más de una raíz.
- `mr doctor --harness all` añade los arneses ausentes como motivos informativos y sigue
  pasando; el gate de lo instalado es el `--harness` concreto.
- `mr verify --repo DIR` es la postvalidación: compara el runtime instalado con su
  manifiesto y reporta los arneses del proyecto; sin `--source` es un diagnóstico de
  disco (no compara con el payload de la release). `mr diagnose` enumera desviaciones y
  `mr repair --harness <nombre> --repo DIR` re-materializa un arnés desviado desde el
  runtime activo (`repair --source` repara el runtime desde un payload verificado).

Para verlo de un vistazo, el panel de escritorio resume estas comprobaciones con un piloto
por agente: [panel.md](panel.md).

## Actualización

```bash
mr update --check   # descarga y verifica en un temporal; no escribe
mr update           # aplica (valor por defecto)
```

`mr update` es el alias canónico de `mr runtime-sync --latest`. Resuelve la última release
del canal, no descarga si ya está al día (`up_to_date`), activa con backup y ejecuta las
migraciones de estado del proyecto. Opciones: `--channel stable|beta`, `--version X`,
`--source DIR` (sin red; con las mismas reglas de autenticación que `mr install --source`, incluido `--allow-unauthenticated`), `--allow-downgrade` para bajar de versión a propósito y
`--auto --maintenance-window HH:MM-HH:MM` para diferir la aplicación fuera de la ventana.

## Rollback

```bash
mr rollback
```

Restaura la release retenida anterior y deja la actual como respaldo. Si no hay una
versión previa (primera instalación), sale con código 1 y el motivo
`no previous runtime release to restore`. El directorio activo y las dos versiones
retenidas comparten sistema de archivos; una activación interrumpida se recupera en la
siguiente ejecución de `install`, `update` o `rollback`.

## Desinstalación

```bash
mr uninstall --harness codex --repo ~/Work/mi-proyecto
mr uninstall --harness codex --user
mr uninstall --dry-run
```

`mr uninstall` elimina solo recursos registrados en un manifiesto cuyo digest sigue
coincidiendo: skills modificadas, skills ajenas y configuración del usuario se conservan.
Con `--harness` retira ese arnés y deja el runtime compartido; sin `--harness` retira el
runtime. `--repo` y `--user` exigen `--harness`.

## Qué no hace falta

- **Python, `uv`, Node o `npm`.** El instalador nativo no los usa; el preflight de
  `run-validation.sh` sí, y eso es solo para desarrollar el repo
  ([local-setup](guides/local-setup.md)).
- **Rust o `cargo`.** Solo si compilas el runtime desde el checkout
  (`cargo build --release --manifest-path runtime/Cargo.toml`).
- **`sudo` ni instalación en `/usr`.** Todo vive en `$XDG_DATA_HOME` y en el destino del
  arnés.
- **Symlinks al checkout.** Los paquetes son directorios reales con digest por archivo.
- **`git` ni clonar el repo.** La release trae el runtime completo; el clon es solo para
  contribuir.

## Entry points retirados en 12.0.0

Los shims de la v11 ya no existen; `mr` es el único comando. Equivalencias:

| Antes (≤ 11.x)                                      | Ahora                                                                |
| --------------------------------------------------- | -------------------------------------------------------------------- |
| `machineroom <subcomando>`                          | `mr <subcomando>`                                                    |
| `machineroom-install runtime-install`               | `mr install`                                                         |
| `machineroom-install runtime-update`                | `mr runtime-sync` o `mr update`                                      |
| `machineroom-install runtime-rollback`              | `mr rollback`                                                        |
| `machineroom-install harness-install --harness H`   | `mr install --harness H`                                             |
| `machineroom-install harness-uninstall --harness H` | `mr uninstall --harness H`                                           |
| `machineroom-install diagnose --repo DIR`           | `mr doctor --target DIR`                                             |
| `machineroom-install repair\|verify\|status`        | `mr repair\|verify\|status`                                          |
| `scripts/install.sh --harness H --target DIR`       | `mr install --harness H --repo DIR`                                  |
| `scripts/install-cursor.sh` / `install-opencode.sh` | `mr install --harness grok-build\|opencode`                          |
| `scripts/bootstrap.sh --version V --harness H ...`  | El bloque de [instalación en un comando](#instalación-en-un-comando) |
| `scripts/runtime-sync.sh install\|update`           | `mr install` / `mr update`                                           |
| `python3 tools/harness/doctor.py`                   | `mr doctor`                                                          |
