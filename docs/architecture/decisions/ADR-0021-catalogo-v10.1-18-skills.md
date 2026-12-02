---
version: "1.0.0"
date: "2026-12-02"
status: "Accepted"
adr_id: "ADR-0021"
priority: "P0"
---

# ADR-0021: Catálogo v10.1 — expansión aditiva a 18 skills

**Fecha:** 2026-12-02
**Estado:** Accepted
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Registrar la ampliación del catálogo vivo de 14 a 18 skills en
  10.1.0: cuatro skills nuevas, registry sin cambios y el handoff de publicación
  de `plan-agentic-loop` hacia `project-status`. Fija qué no se reabre en este
  incremento.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Decisión del producto machineroom.
  Los consumidores del catálogo actualizan el índice y los intents; no cambian
  los handoffs de fase salvo que adopten las skills nuevas por discovery.

## Contexto

Tras ADR-0019 el catálogo quedó en 14 skills. Cuatro capacidades desarrolladas
fuera del repo (`definition-of-done`, `agentic-loop`, `spec-driven-development`,
`design-system-audit`) debían entrar en el catálogo cerrado con nombres de
dominio, frontmatter del estándar y descubrimiento vía Grok Build / Codex /
OpenCode, sin romper el plano de ejecución (`tools/execution`, 10 tools / 40 ops)
ni el router de fases (`define` → `plan-specification`).

## Decisión

1. **Catálogo de 18 skills** en los mismos cinco dominios. Altas:
   - `project-definition-of-done` (`project` / `audit`)
   - `plan-agentic-loop` (`plan` / `orchestrator`)
   - `plan-spec-driven` (`plan` / `orchestrator`)
   - `web-design-system-audit` (`web` / `audit`)
2. **Registry intacto.** Ninguna de las cuatro entra en
   `tools/execution/registry.yaml`. Las auditorías no declaran
   `metadata.execution`. `plan-agentic-loop` tampoco: no hay operación
   registrada y `skill_spec.py` lo exige si el campo existe.
3. **Handoffs de fase sin cambio.** `.machineroom/project.yaml` sigue con
   `define: plan-specification`. Las skills nuevas se descubren por
   `description` e `intent-map.yaml`.
4. **Publish solo vía `project-status`.** El stop `dod-passed` de
   `plan-agentic-loop` entrega a `→ project-status`; no hace commit, PR ni
   merge a `main`.
5. **Versión de producto 10.1.0** (minor, aditivo). ADR-0019 permanece como
   historia del corte a 14. Snapshot
   `docs/architecture/skill-index-10.1.0.json` con
   `"version": "9.0.0"` (esquema del generador).
6. **References en español** se aceptan en este incremento. La traducción al
   inglés del cuerpo de progressive disclosure queda para un incremento
   posterior.

## Consecuencias

- Conteos vivos (docs, tests, install, doctor) pasan de 14 a 18.
- El registry y el número de operaciones se mantienen (10 / 40).
- Intent-map gana cuatro intents; no se reutilizan patterns genéricos de
  `especificar` (`spec`) ni de `release`.

## Prioridad

**P0.** Sin este ADR el catálogo y los gates divergen respecto al incremento
que ya se publica en 10.1.0.

## Checklist de implementación

- [x] Cuatro directorios en `skills/` con `SKILL.md` válidos.
- [x] Índice regenerado y snapshot `skill-index-10.1.0.json`.
- [x] Tests de conteo (18 / USER_SCOPE 24) y `AUDIT_SKILLS` actualizados.
- [x] Intent-map con intents distintos y sin colisión con `plan-specification`
      / `project-status`.
- [x] Docs vivos y prosa «18 skills»; SPEC obsoleta archivada.
- [x] `make validate` verde.

## Alternativas consideradas

- **Major 11.0.0.** Rechazada: no se eliminan ni se renombran skills existentes.
- **Registrar `plan-agentic-loop` en el registry.** Fuera de alcance: el
  incremento es de catálogo y discovery, no de nuevas operaciones mutadoras.
- **Cambiar `define` a `plan-spec-driven`.** Rechazada: la skill es aditiva y
  con señales de aprobación propias; el handoff de fase permanece.

## Relacionados

- [ADR-0019](./ADR-0019-catalogo-v9-14-skills.md) — corte histórico a 14.
- [tasks/plan-10.1.0-integrate-new-skills.md](../../../tasks/plan-10.1.0-integrate-new-skills.md)
