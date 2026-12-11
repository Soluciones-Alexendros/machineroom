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

| Necesario        | Para qué                                                                        |
| ---------------- | ------------------------------------------------------------------------------- |
| Linux x86_64     | La release es `x86_64-unknown-linux-musl`: binario estático.                    |
| `gh` autenticado | Descargar la release y ejecutar `gh attestation verify`.                        |
| `tar` y `gzip`   | Extraer `machineroom-<versión>.tar.gz` para obtener el `mr` inicial.            |
| Nada más         | Checksum, atestación e inventario los verifica `mr`; no hay que hacerlo a mano. |

Sin red ni `gh` puedes instalar desde un payload local con `--source DIR` (ver
[instalación desde un payload local](#instalación-desde-un-payload-local)).

## Instalación en un comando

En una máquina limpia el único paso previo es obtener el `mr` que trae la propia release.
Este bloque lo descarga, y ese `mr` instala el runtime y el arnés del proyecto con la
verificación posterior:

```bash
tag=$(gh release view --repo Soluciones-Alexendros/machineroom --json tagName --jq .tagName)
mkdir -p /tmp/mr-release
gh release download "v${tag#v}" --repo Soluciones-Alexendros/machineroom \
  --pattern "machineroom-*.tar.gz" --pattern SHA256SUMS --dir /tmp/mr-release
tar -xzf /tmp/mr-release/machineroom-*.tar.gz -C /tmp/mr-release
/tmp/mr-release/machineroom-*/bin/mr install --version "${tag#v}" \
  --harness codex --repo ~/Work/mi-proyecto --verify
```

Qué hace cada paso:

1. `gh release view` resuelve el tag publicado más reciente.
2. `gh release download` trae el archivo y su `SHA256SUMS`.
3. `tar` extrae el payload; `bin/mr` es el runtime de esa release.
4. `mr install` descarga la release otra vez, comprueba el checksum, la atestación y el
   inventario `machineroom.lock`, extrae con límites de tamaño y rutas, activa el runtime
   de forma atómica y materializa los paquetes del arnés.

Sustituye `codex` por `grok-build` u `opencode`, o usa `--harness all` para los tres.
`--verify` convierte la instalación en su propio gate: sale distinto de 0 si algún digest
no coincide. Otras opciones: `--dry-run` preflight sin escribir, `--components skills|full`
(`full` solo para `grok-build`, y es su valor por defecto) y `--repo DIR` para el proyecto
consumidor. `--repo` y `--user` exigen `--harness`.

`mr install` sin `--harness` instala solo el runtime. Sin `--version` resuelve la última
release del canal `stable`.

### Instalación desde un payload local

`--source DIR` instala desde un árbol con forma de release, útil sin red o para probar un
payload antes de publicarlo:

```bash
mr install --source /tmp/machineroom-11.2.1 --harness codex --repo ~/Work/mi-proyecto --verify
```

El árbol debe tener forma de release: `package.json` con la versión, `skills/`, `.cursor/`,
`tools/execution/` y `machineroom.lock`; `bin/mr` y `bin/mr-mcp` si quieres que el runtime
instalado traiga los binarios. Un `git archive` del checkout más `bin/` y el lock generado
sirve como payload. No se acepta un checkout con `.git`, y sin `--version` se usa la
versión de `package.json`. Si junto al árbol existen `machineroom-<versión>.tar.gz` y
`SHA256SUMS`, se autentican también con `gh`; si no, `mr` verifica el inventario local y
no usa red.

## Instalación de cada arnés

Proyecto (escribe solo dentro del repo):

```bash
mr install --harness grok-build --repo ~/Work/mi-proyecto
mr install --harness codex --repo ~/Work/mi-proyecto
mr install --harness opencode --repo ~/Work/mi-proyecto
```

Usuario (única ruta que escribe en `$HOME`):

```bash
mr install --harness grok-build --user
mr install --harness codex --user
mr install --harness opencode --user
```

| Arnés      | Destino de proyecto | Destino de usuario                           | Componentes                                      |
| ---------- | ------------------- | -------------------------------------------- | ------------------------------------------------ |
| Grok Build | `<repo>/.cursor`    | `~/.cursor`                                  | skills, agents, hooks, rules (`--user` sin rule) |
| Codex CLI  | `<repo>/.agents`    | `~/.agents`                                  | skills                                           |
| OpenCode   | `<repo>/.opencode`  | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills, agents                                   |

El detalle de componentes, manifiestos y migración de `~/.codex/skills` está en
[harness-setup.md](harness-setup.md).

## Verificación

```bash
RUNTIME="${XDG_DATA_HOME:-$HOME/.local/share}/machineroom"
mr doctor --fast --runtime "$RUNTIME/current"
mr doctor --harness codex --target ~/Work/mi-proyecto --source "$RUNTIME/current"
mr verify --repo ~/Work/mi-proyecto
```

- `mr doctor --fast` revalida el payload del runtime instalado sin red.
- `mr doctor --harness <nombre>` compara el manifiesto y cada digest del arnés.
  `--source` apunta al runtime instalado (de donde salieron los paquetes); sin él, `mr`
  valida el `--target` como si fuera un checkout y un proyecto consumidor falla por no
  tener `package.json` ni `skills/registry.yaml` propios.
- `mr doctor --harness all` añade los arneses ausentes como motivos informativos y sigue
  pasando; el gate de lo instalado es el `--harness` concreto.
- `mr verify --repo DIR` es la postvalidación: compara el runtime instalado con su
  manifiesto y reporta los arneses del proyecto; sin `--source` es un diagnóstico de
  disco (no compara con el payload de la release). `mr diagnose` enumera desviaciones y
  `mr repair --harness <nombre> --repo DIR` re-materializa un arnés desviado desde el
  runtime activo (`repair --source` repara el runtime desde un payload verificado).

## Actualización

```bash
mr update --check   # descarga y verifica en un temporal; no escribe
mr update           # aplica (valor por defecto)
```

`mr update` es el alias canónico de `mr runtime-sync --latest`. Resuelve la última release
del canal, no descarga si ya está al día (`up_to_date`), activa con backup y ejecuta las
migraciones de estado del proyecto. Opciones: `--channel stable|beta`, `--version X`,
`--source DIR` (sin red), `--allow-downgrade` para bajar de versión a propósito y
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

## Entry points legacy

`machineroom`, `machineroom-install`, `scripts/install*.sh`, `scripts/bootstrap.sh` y
`scripts/runtime-sync.sh` son **shims**: avisan por stderr, delegan en `mr` y propagan su
código de salida; se retiran en la v12. `MR_SHIM_STRICT=1` imprime el comando nuevo y sale
con código 2 sin ejecutar. La lista y su delegación están en
[harness-setup.md](harness-setup.md#shims-legacy).
