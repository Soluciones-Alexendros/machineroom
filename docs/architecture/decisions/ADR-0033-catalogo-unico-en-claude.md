---
version: "1.0.0"
date: "2026-12-20"
status: "Accepted"
adr_id: "ADR-0033"
priority: "P1"
---

# ADR-0033: Catálogo único en `.claude` para Claude Code, Grok Build y OpenCode

**Fecha:** 2026-12-20
**Estado:** Accepted
**Prioridad:** P1

### Propósito de este documento

- **Objetivos:** Registrar por qué `mr install --harness all` materializa el catálogo de skills una sola vez, en el árbol de Claude Code, y qué reciben los demás clientes.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión, Consecuencias, Prioridad, Checklist de implementación, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Los comandos viven en [install.md](../../install.md#instalación-única-para-los-tres-agentes); los destinos y el formato, en [harness-setup.md](../../harness-setup.md).

## Contexto

`mr install --harness all --user` copiaba el catálogo a `~/.cursor`, `~/.agents`,
`~/.config/opencode` y `~/.claude`. Según la documentación vigente (diciembre de 2026):

- El terminal de Grok Build lee `.grok/skills`, todo el árbol de Claude Code (skills, MCP,
  agents, hooks) y `~/.agents/skills`
  ([docs](https://docs.grok.com/build/features/skills-plugins-marketplaces)). La app de
  escritorio sigue leyendo `.cursor/`.
- OpenCode lee su raíz, `.claude/skills` y `.agents/skills`, y resuelve los ids repetidos
  quedándose con la última fuente ([docs](https://opencode.ai/docs/skills)).

Con cuatro copias, Grok Build cargaba cada skill dos veces y OpenCode tres: más contexto y
más superficie que verificar, sin ganar nada.

## Decisión

- `mr install --harness all` instala `claude-code` (`full`: skills, agents, MCP y hooks) como
  único catálogo y `opencode` con `--components config`: solo sus perfiles de agente, sin
  paquetes de skill. Si OpenCode tenía skills propias de una instalación anterior, se podan
  mediante el journal.
- `grok-build` (`.cursor`, app de escritorio) y `codex` (`.agents`) siguen disponibles por
  nombre, pero salen de `all`.
- `mr doctor` comprueba `opencode-single-catalog` (una instalación `config` exige el catálogo
  de `claude-code`) y avisa con `discovery-duplicates` cuando un cliente ve una skill del
  catálogo en más de una raíz.

## Consecuencias

- Una sola copia que verificar y actualizar; los tres agentes ven las mismas versiones.
- Grok Build y OpenCode leen el `SKILL.md` renderizado para Claude (`user-invocable`,
  `disable-model-invocation`), campos que ambos interpretan.
- Quien use la app de escritorio de Grok Build instala `grok-build` aparte y acepta el aviso
  de duplicados en el terminal de Grok si usa los dos.
- OpenCode depende de su compatibilidad con `.claude/skills`; si la retira, `config` deja de
  bastar y `opencode-single-catalog` lo detectará solo por el lado de MachineRoom.

## Prioridad

**P1**: es la base del criterio "una sola instalación accesible desde los 3 agentes" y del
panel de estado, que lee `mr doctor`.

## Checklist de implementación

- [x] `Components::Config` para OpenCode, poda de skills propias y verificación sin paquetes.
- [x] `install --harness all` → `claude-code` + `opencode` (`config`).
- [x] Checks `opencode-single-catalog` y `discovery-duplicates` en `mr doctor`.
- [x] MCP de MachineRoom en `opencode.json` (OpenCode no lee `~/.claude.json`).
- [x] Job de CI de instalación única sobre Arch (`test_single_install.sh` en `e2e-install-matrix`).

## Alternativas

- **Una copia por agente (estado anterior):** descartada por los duplicados.
- **Copia única más `~/.cursor`:** útil solo para la app de escritorio de Grok Build; queda
  como instalación explícita de `grok-build`.

## Relacionados

- [ADR-0027](./ADR-0027-formato-artefacto-skills.md) — formato del paquete de skill.
