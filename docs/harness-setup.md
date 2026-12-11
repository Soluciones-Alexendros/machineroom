# Formato de instalación de arneses

### Propósito de este documento

- **Objetivos:** Describir qué materializa `mr install` en cada arnés: componentes, rutas, manifiestos y digests.
- **Estructura:** Esta meta-sección → resumen → arneses y destinos → formato instalado → componentes por arnés → instalaciones legacy → shims.
- **Contenido a integrar según contexto:** Los comandos de instalación, verificación, actualización, rollback y desinstalación están en [install.md](install.md); este documento no los repite. La matriz e2e que los prueba está en [ci.md](ci.md#matriz-e2e-de-instalación).

## Resumen

`skills/` es el único catálogo versionado. Los adaptadores nativos del runtime
(`runtime/src/harness/`) construyen **paquetes de skill** desde el runtime activo y los
materializan en cada arnés como directorios reales con manifiesto y digest por archivo. No
hay symlinks al checkout y la instalación no necesita `python3` ni `uv` (#179).

Arneses soportados: `grok-build`, `codex` y `opencode`. Pi no está soportado.

## Arneses y destinos

| Arnés      | Destino de proyecto | Destino de usuario                           | Componentes                                      |
| ---------- | ------------------- | -------------------------------------------- | ------------------------------------------------ |
| Grok Build | `<repo>/.cursor`    | `~/.cursor`                                  | skills, agents, hooks, rules (`--user` sin rule) |
| Codex CLI  | `<repo>/.agents`    | `~/.agents`                                  | skills                                           |
| OpenCode   | `<repo>/.opencode`  | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills, agents                                   |

`--components full` es el valor por defecto de `grok-build` y lo rechazan los otros dos,
que no envían hooks ni rules. `--repo`/`--target` no escriben `$HOME`; `--user` es la
única ruta que escribe el directorio de usuario.

## Formato instalado

Cada instalación materializa directorios y registra lo que posee:

| Ruta                                             | Contenido                                                       |
| ------------------------------------------------ | --------------------------------------------------------------- |
| `<target>/skills/<name>/`                        | `SKILL.md`, `references/`, `scripts/`, `evals/`                 |
| `<target>/skills/<name>/.machineroom-skill.json` | nombre, versión, digest del paquete y `sha256`/modo por archivo |
| `<target>/.machineroom-install.json`             | arnés, alcance, versión de origen, digests y ficheros           |
| `<target>/.machineroom-install-journal.json`     | journal write-ahead; se borra tras una instalación correcta     |

`mr doctor` valida el manifiesto de instalación y cada digest; un paquete manipulado o
incompleto es un fallo de nivel A. `mr repair` re-materializa un arnés desviado desde el
runtime instalado y `mr uninstall` elimina solo recursos registrados cuyo digest sigue
coincidiendo.

Las instalaciones legacy basadas en symlinks no tienen manifiesto nuevo: `mr doctor` las
sigue diagnosticando con la comprobación histórica de enlaces (informan `pass`) y
`mr uninstall` elimina solo los enlaces que resuelven dentro del runtime registrado.

## Componentes por arnés

**Grok Build.** El alcance de proyecto materializa `agents/`, `hooks/`,
`rules/machineroom.mdc` y `hooks.json` bajo `<repo>/.cursor`. El de usuario omite la rule
de proyecto (los clientes compatibles con Cursor guardan las rules de usuario en
Customize → Rules) y reescribe los comandos de hook con rutas absolutas del runtime. Ambos
alcances incluyen el mismo manifiesto y digests, así que `mr doctor --full --harness
grok-build` verifica el conjunto completo.

**Codex CLI.** Detecta además las ubicaciones legacy `~/.codex/skills` y
`<repo>/.codex/skills`: una instalación migra los enlaces registrados por un manifiesto
anterior y una entrada ajena aborta antes de escribir.

**OpenCode.** Recibe también los perfiles de agente como
`.opencode/agents/mr-<profile>.md`, derivados de los mismos `.cursor/agents` generados que
viajan en el payload. Los perfiles de solo lectura niegan `edit` y `shell`; los ficheros se
registran en el manifiesto y se verifican como cualquier otro componente. Codex no tiene
superficie de agentes y no recibe ninguno.

## Shims legacy

`machineroom`, `machineroom-install`, `scripts/install.sh`, `scripts/install-cursor.sh`,
`scripts/install-opencode.sh`, `scripts/bootstrap.sh` y `scripts/runtime-sync.sh` son
**shims** deprecados que delegan en `mr install`, `mr update` o `mr uninstall`. Avisan por
stderr y salen con código 2 con `MR_SHIM_STRICT=1`; se retiran en la v12.

`cursor` es un alias de `grok-build` y `pi` se rechaza. `tools/harness/installer_cli.py` se
retiró: ningún paso de la instalación necesita Python.
