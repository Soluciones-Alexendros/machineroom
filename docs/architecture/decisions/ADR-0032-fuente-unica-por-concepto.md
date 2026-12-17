---
version: "1.0.0"
date: "2026-12-12"
status: "Accepted"
adr_id: "ADR-0032"
priority: "P3"
---

# ADR-0032: Fuente única por concepto de instrucción (cierre de M17 / #176)

**Fecha:** 2026-12-12
**Estado:** Accepted
**Prioridad:** P3

### Propósito de este documento

- **Objetivos:** Fijar el criterio con el que se cierra #176. La issue pedía un
  documento canónico del que se generasen las reglas de cada arnés; lo que se
  implementó es una fuente única por concepto, validada en CI.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Revisar si aparece un arnés cuyas
  reglas solo puedan generarse.

## Contexto

Las instrucciones viven en `AGENTS.md`, `.cursor/rules/machineroom.mdc`,
`docs/STANDARD.md` y otros documentos. Cada fichero lo lee un cliente distinto y
tiene su propio formato (frontmatter MDC, Markdown de agentes, guía humana). Un
documento único del que se generen todos tendría que mezclar audiencias y añadiría
un generador más que mantener.

`tools/validate/docs_ssot.py` ya implementa otra garantía:

- cada concepto normativo tiene **un único fichero propietario**;
- el validador falla si otro fichero de instrucciones repite sus marcadores;
- también falla si el propietario deja de enunciarlo;
- y falla si el mapa de `docs/STANDARD.md` y el del validador divergen.

## Decisión

1. El criterio de #176 es **«fuente única por concepto»**, no un documento único
   del que se generen las reglas.
2. Los demás ficheros **enlazan** al propietario en lugar de copiar el texto.
3. `docs_ssot.py` forma parte de `make validate` y de la CI, y es el test de
   divergencia que pedía la issue.

## Consecuencias

- Positivas: cada cliente conserva su formato nativo y no puede haber dos copias
  normativas divergentes del mismo contrato.
- Trade-offs: el texto de unión entre ficheros sigue escribiéndose a mano. Solo se
  valida lo normativo que está registrado en `CONCEPTS`.

## Prioridad

**P3**: formaliza un criterio que ya está implementado.

## Checklist de implementación

- [x] Mapa de conceptos en `docs/STANDARD.md` («Instruction sources (SSOT)»).
- [x] `tools/validate/docs_ssot.py` con tests y en `make validate`.
- [ ] Registrar un concepto nuevo en `CONCEPTS` cada vez que se añada una regla
      normativa compartida.

## Alternativas

- **Generar las reglas de cada arnés desde un documento canónico**: descartado
  por mezclar audiencias y formatos sin reducir el riesgo real, que es la
  divergencia normativa, y ese riesgo ya lo cubre el validador.

## Relacionados

- Issue #176 (M17).
- `docs/STANDARD.md`, `tools/validate/docs_ssot.py`.
