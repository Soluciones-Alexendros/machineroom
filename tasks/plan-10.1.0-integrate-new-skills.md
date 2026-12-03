# Plan 10.1.0 — Integración de 4 skills (catálogo 14 → 18)

> Plan canónico de este incremento. Fuente de verdad. No crear trackers paralelos.
> Paquetes de partida: `integration-a.zip` + `t2-complements.tar.gz`.

## Objetivo

Integrar de forma canónica las cuatro skills
(`project-definition-of-done`, `plan-agentic-loop`, `plan-spec-driven`,
`web-design-system-audit`) en el catálogo vivo de machineroom, adaptadas al
estándar del repo. Resultado: 18 skills, índice regenerado, snapshot
`skill-index-10.1.0.json`, versión de producto **10.1.0**.

## Decisiones cerradas

| #   | Decisión         | Valor                                                                                            |
| --- | ---------------- | ------------------------------------------------------------------------------------------------ |
| D1  | Estrategia       | Opción A — integración completa en catálogo cerrado                                              |
| D2  | Nombres          | `project-definition-of-done`, `plan-agentic-loop`, `plan-spec-driven`, `web-design-system-audit` |
| D3  | Dominios / tipos | project/audit · plan/orchestrator · plan/orchestrator · web/audit                                |
| D4  | Registry         | Intact (10 tools / 40 ops); sin `metadata.execution` en las nuevas                               |
| D5  | Handoffs de fase | Sin cambio (`define` = `plan-specification`)                                                     |
| D6  | Publish del loop | Handoff `→ project-status`                                                                       |
| D7  | Versión          | 10.1.0 (minor); ADR-0021                                                                         |
| D8  | References ES    | Aceptadas; traducción diferida (ADR-0021)                                                        |

## Alcance

### Dentro

- Copiar y completar las 4 skills en `skills/`
- Regenerar índice y snapshot 10.1.0
- Actualizar README, TAXONOMY, AGENTS, routing/harness docs, intent-map, tests de conteo
- Archivar SPEC obsoleta; corregir STANDARD compatibility
- CHANGELOG + bumps; ADR-0021
- `make validate` + install grok-build

### Fuera

- Ampliar el registry o el plano de ejecución
- Nuevos dominios de taxonomía
- Publicación de release/tag (queda para cierre con `project-status`)

## Criterios de aceptación

1. `skills/` contiene exactamente 18 directorios con `SKILL.md` válidos.
2. `make validate` pasa; snapshot `skill-index-10.1.0.json` con `"version": "9.0.0"`.
3. Docs vivos declaran 18 skills; `.machineroom/SPEC.md` archivada.
4. `docs/STANDARD.md` closed set `grok-build, codex, opencode`.
5. Install grok-build enlaza las 4 skills nuevas.
