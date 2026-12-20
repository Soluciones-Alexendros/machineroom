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

Arneses soportados: `grok-build`, `codex`, `opencode` y `claude-code`. Pi no está soportado.

## Arneses y destinos

| Arnés       | Destino de proyecto | Destino de usuario                           | Componentes                                                   |
| ----------- | ------------------- | -------------------------------------------- | ------------------------------------------------------------- |
| Grok Build  | `<repo>/.cursor`    | `~/.cursor`                                  | skills, agents, hooks, rules (`--user` sin rule)              |
| Codex CLI   | `<repo>/.agents`    | `~/.agents`                                  | skills                                                        |
| OpenCode    | `<repo>/.opencode`  | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills, agents, MCP (`config`: agents y MCP)                  |
| Claude Code | `<repo>/.claude`    | `~/.claude`                                  | skills, agents, rule (`--user` sin rule), MCP, hooks (`full`) |

`--components full` es el valor por defecto de `grok-build` y `claude-code`, y lo
rechazan Codex y OpenCode. `--components config` solo existe para OpenCode: registra sus
agents y el MCP con `"components": "config"` y `"skills": []` en el manifiesto, y la verificación
no espera paquetes porque OpenCode descubre el catálogo de `.claude/skills`. Es la variante de la
[instalación única](install.md#instalación-única-para-los-tres-agentes) ([ADR-0033](architecture/decisions/ADR-0033-catalogo-unico-en-claude.md)). Claude Code instala el `SKILL.md` renderizado junto a
`scripts/`, `references/` y `evals/` del catálogo, fusiona `mcpServers.machineroom`
en `<repo>/.mcp.json` o `~/.claude.json`, y en `full` fusiona los hooks
`session-start`, `route-context` y `shell-gate` con `--protocol claude` en
`<repo>/.claude/settings.json` o `~/.claude/settings.json`. El comando es
`{runtime}/bin/mr`, sin `python3`. `--repo`/`--target` no escriben `$HOME`; `--user`
es la única ruta que escribe el directorio de usuario. OpenCode no lee `~/.claude.json`:
`mr install` fusiona `mcp.servers.machineroom` (`type: local`, ruta absoluta a
`{runtime}/bin/mr-mcp`) en `opencode.json` de la raíz de usuario o del proyecto, conserva
las claves ajenas, aborta si esa clave ya existe con otro valor y no reescribe un
`opencode.json` con comentarios: lo deja intacto y lo avisa en `notes`. `mr uninstall` la
retira si el fichero no cambió desde la instalación. `mr surface` sigue
materializando la vía de convivencia y no sustituye a `mr install`.

## Formato instalado

Cada instalación materializa directorios y registra lo que posee:

| Ruta                                             | Contenido                                                       |
| ------------------------------------------------ | --------------------------------------------------------------- |
| `<target>/skills/<name>/`                        | `SKILL.md`, `references/`, `scripts/`, `evals/`                 |
| `<target>/skills/<name>/.machineroom-skill.json` | nombre, versión, digest del paquete y `sha256`/modo por archivo |
| `<target>/.machineroom-install.json`             | arnés, alcance, versión de origen, digests y ficheros           |
| `<target>/.machineroom-install-journal.json`     | journal write-ahead; se borra tras una instalación correcta     |
| `<surface-root>/.machineroom-surface.json`       | superficie, ficheros copiados y registro del merge de settings  |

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

**Claude Code.** `mr doctor --harness claude-code` revalida el manifiesto, los digests
y que el merge de MCP y hooks conserve las settings ajenas. `--native` pide al
binario `claude` el descubrimiento de `<repo>/.claude/skills`; si el binario no está
en `PATH`, el nivel B queda `not_run`. El nivel C ejecuta el `shell-gate` instalado.

**OpenCode.** Recibe también los perfiles de agente como
`.opencode/agents/mr-<profile>.md`, derivados de los mismos `.cursor/agents` generados que
viajan en el payload. Los perfiles de solo lectura niegan `edit` y `shell`; los ficheros se
registran en el manifiesto y se verifican como cualquier otro componente. Codex no tiene
superficie de agentes y no recibe ninguno.

## Entry points retirados

Los shims de la v11 (`machineroom`, `machineroom-install`, `scripts/install*.sh`,
`scripts/bootstrap.sh`, `scripts/runtime-sync.sh`) se retiraron en la 12.0.0. Las
equivalencias con `mr` están en
[install.md](install.md#entry-points-retirados-en-1200).

`cursor` es un alias de `grok-build` y `pi` se rechaza. `tools/harness/installer_cli.py` se
retiró: ningún paso de la instalación necesita Python.
