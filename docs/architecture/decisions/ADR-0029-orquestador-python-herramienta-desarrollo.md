---
version: "1.0.0"
date: "2026-12-11"
status: "Accepted"
adr_id: "ADR-0029"
priority: "P2"
---

# ADR-0029: `mr run` es la única ruta de ejecución; el orquestador Python es herramienta de desarrollo

**Fecha:** 2026-12-11
**Estado:** Accepted
**Prioridad:** P2

### Propósito de este documento

- **Objetivos:** Cerrar la ambigüedad sobre `tools/orchestrator/` y
  `tools/harness/{grok,cursor}.py` tras la retirada de `MR_CORE`; fijar qué es
  producto y qué es herramienta interna.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** No reintroducir el orquestador Python
  en ninguna ruta de instalación, actualización o ejecución de planes.

## Contexto

Tras v11.1.0 el binario `mr` ejecuta planes guardados de forma nativa
(`plan_run::execute` → `native_plan`), instala y verifica arneses sin Python y no
lee `MR_CORE`. Sin embargo siguen en el árbol:

- `tools/orchestrator/` (runner, scheduler, worktrees, verifiers) y sus tests;
- `tools/operator_cli.py` y `tools/operator_routines.py`;
- `tools/harness/grok.py` y `tools/harness/cursor.py`, usados solo por el
  orquestador y por lanes de descubrimiento en shell.

Ninguna ruta del producto los invoca: `mr run PLAN` ya no los ejecuta, y el
cacheo del _operator bundle_ en `release.rs` solo actúa si el payload contiene
`tools/operator_cli.py` (los payloads actuales no lo incluyen).

## Decisión

1. `mr run` es la **única** ruta de ejecución de planes soportada por el producto.
2. `tools/orchestrator/` y `tools/operator_cli.py` se declaran **herramientas de
   desarrollo**: no se empaquetan, no se instalan y no son requisito de ninguna
   operación de `mr`.
3. `tools/operator_routines.py` se conserva: `tools/skill-router/route.py` lo usa
   como dato de rutinas.
4. Los checks de descubrimiento de `tools/harness/grok.py` y
   `tools/harness/cursor.py` viven en `mr doctor --native` (niveles A/B/C).
   Ambos módulos se retiraron en 11.3.0 (#207).
5. La retirada física del orquestador y de esos dos adaptadores se hizo en un
   incremento propio (11.3.0, #207), con su release.

## Consecuencias

- Positivas: una sola ruta de ejecución documentada; nadie confunde el
  orquestador con el producto; el inventario de release no lo arrastra y el
  árbol ya no mantiene dos ejecutores.
- Trade-offs históricos: el orquestador Python permitía paralelismo y
  verificadores basados en pytest; `mr run` los declara `blocked` en vez de
  mantener una segunda ruta.

## Prioridad

**P2**: no bloquea operación ni publicación. Afecta a mantenibilidad y al tamaño
del árbol.

## Checklist de implementación

- [x] `mr run PLAN` nativo y sin `MR_CORE` (v11.0.0).
- [x] `installer_cli.py` retirado; CI instala con `mr` (v11.1.0).
- [x] Documentar el orquestador como herramienta de desarrollo.
- [x] Portar los checks de descubrimiento de `harness.grok`/`harness.cursor` a
      `mr doctor --native` y retirar ambos módulos (11.3.0).
- [x] Retirar `tools/orchestrator/` y `tools/operator_cli.py` con sus lanes e2e
      (11.3.0); `make e2e-orchestration` cubre `plan_exec` y Cursor nativo.

## Alternativas

- **Borrar el orquestador en el mismo incremento:** descartado; exige reescribir
  cuatro lanes e2e y el descubrimiento nativo en una sola PR, con riesgo de
  perder cobertura sin sustituto.
- **Mantener el orquestador como producto:** descartado; duplica `mr run` y
  contradice el objetivo del monolito.

## Relacionados

- [ADR-0022](./ADR-0022-machineroom-runtime-rust.md) — núcleo Rust.
- [ADR-0026](./ADR-0026-contrato-binario-unico-mr.md) — contrato del binario único.
- Issue #170 — adaptadores de arnés nativos.
- `docs/plan-execution.md`.
