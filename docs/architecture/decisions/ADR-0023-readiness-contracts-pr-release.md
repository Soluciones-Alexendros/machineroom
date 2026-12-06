---
version: "1.0.0"
date: "2026-12-06"
status: "Proposed"
adr_id: "ADR-0023"
priority: "P0"
---

# ADR-0023: Readiness contracts layout and PR/release exceptions

**Fecha:** 2026-12-06
**Estado:** Proposed
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Fijar el layout del motor de readiness, la separación PR vs release, y el régimen de excepciones sin reabrir la propiedad del canon (ADR-0016/0018) ni el check único (ADR-0013).
- **Estructura:** Frontmatter → H1 → meta → Contexto, Decisión, Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** No copiar a productos. Los productos consumen criterios vía configuración; el host del canon implementa `config/readiness` y `tools/readiness`.

## Contexto

La baseline F0 del Product Readiness Engine necesita un sitio canónico para catálogo YAML, esquemas, evaluación determinista y evidencias, sin duplicar `tools/validate` ni meter una segunda implementación en skills. H04 exige fail-closed en `ci-gate` con lista explícita de jobs. ADR-0012 (auto-merge sin approvals) permanece; hace falta documentar cuándo una excepción de release no puede confundirse con DoD completo, especialmente en criptografía y seguridad.

## Decisión

1. **Layout:** `config/readiness/{criteria.yaml,fleet.yaml,profiles/,schemas/}` y `tools/readiness/{catalog.py,evaluation/,evidence/,reporting/,tests/}`. Las skills (`project-status`, `project-definition-of-done`, `plan-agentic-loop`) son interfaz de agentes, no el motor.
2. **Catálogo:** Markdown de referencia generado desde YAML (`docs/readiness/criteria-reference.md`) con prueba de paridad. `policy_digest` SHA-256 del catálogo+perfiles.
3. **Estados de criterio:** `PASS` | `FAIL` | `UNKNOWN` | `ERROR` | `N/A`. `N/A` solo con regla verificable y justificación. Skip / no ejecutado / evidencia caducada nunca son PASS.
4. **PR vs release:** Un PR puede aprobarse si no introduce regresiones y cumple controles obligatorios de PR; la deuda preexistente queda en roadmap. Release GO exige DoD (M=0, B=0) sobre el commit/artefacto. `GO_WITH_EXCEPTION` requiere motivo, alcance, responsable y caducidad; **nunca** se etiqueta como DoD completo. Seguridad bloqueante confirmada no admite excepción automática.
5. **ci-gate:** `REQUIRED_JOBS` no vacío; callers de flota (Python gate y templates `stacks/*/ci.yml`) fallan en cerrado ante needs vacío o job requerido ausente. Compatible con ADR-0013 (nombre del check) y ADR-0012 (`hold`).
6. **Auto-merge:** ADR-0012 se mantiene. Excepciones cripto/seguridad se documentan aquí; no se cambian silenciosamente.

## Consecuencias

- F2 puede añadir adaptadores y CLI sin mover el catálogo.
- Productos no reciben gates de readiness hasta oleadas posteriores (modo informativo primero).
- Hasta Accepted, consumidores no deben tratar este ADR como contrato de flota cerrado.

## Prioridad

**P0.** Sin layout y fail-closed, el motor no puede evaluar sin falso PASS.

## Checklist de implementación

- [x] `config/readiness` + `tools/readiness` esqueleto F1
- [x] `ci_gate` + callers con `REQUIRED_JOBS` / jq fail-closed
- [x] Evaluator + evidencia + golden tests
- [ ] Accepted tras revisión humana
- [ ] CLI `audit`/`readiness` (F2)
- [ ] Workflow reusable readiness (F5)

## Alternativas

- **Motor solo en skills:** descartado; duplica ejecución y evade `tools/execution`.
- **OPA/Conftest desde el día 1:** descartado; JSON Schema + Python bastan en F1.
- **Cambiar ADR-0012 a exigir approvals en cripto:** fuera de alcance; se documenta excepción explícita, no se muda el auto-merge por defecto.

## Relacionados

- [ADR-0012](./ADR-0012-solo-dev-automerge-sin-revision.md)
- [ADR-0013](./ADR-0013-check-unico-ci-gate.md)
- [ADR-0016](./ADR-0016-autoworkspace-host-del-canon.md)
- [ADR-0018](./ADR-0018-rename-a-machineroom.md)
- [docs/readiness/README.md](../../readiness/README.md)
