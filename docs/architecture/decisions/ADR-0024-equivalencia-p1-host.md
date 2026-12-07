---
version: "1.0.0"
date: "2026-12-07"
status: "Proposed"
adr_id: "ADR-0024"
priority: "P1"
---

# ADR-0024: Equivalencia P1 del repositorio host

**Fecha:** 2026-12-07
**Estado:** Proposed
**Prioridad:** P1

### Propósito de este documento

- **Objetivos:** Fijar cuándo `machineroom`, como host del canon, satisface los criterios P1 que los repos consumidores cumplen llamando a sus reutilizables.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión, Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Aplica solo al repo declarado como `canon_host` en `config/readiness/fleet.yaml`; no rebaja el estándar de ningún consumidor.

## Contexto

El perfil P1 de la flota exige que cada producto llame a los workflows
reutilizables por SHA (`caller-reusable-path`) y que su `AGENTS.md` reproduzca el
contrato de flota. `machineroom` es el origen de esos reutilizables y de ese
contrato: no puede llamarse a sí mismo como un consumidor sin crear un ciclo y
sin duplicar el canon. Un evaluador ingenuo marca dos falsos negativos:
"no hay caller de reusable" y "AGENTS.md no es una copia del contrato".

## Decisión

Para el repositorio cuyo nombre coincide con `canon_host` en
`config/readiness/fleet.yaml`:

1. La evidencia de `caller-reusable-path` se satisface con la definición
   versionada de los reutilizables en `.github/workflows/reusable-*.yml` **y**
   su invocación desde `.github/workflows/ci.yml` mediante `uses: ./.github/…`
   o por SHA dentro del mismo repositorio.
2. La evidencia de estructura de `AGENTS.md` se satisface con el `AGENTS.md`
   raíz que declara cumplimiento explícito del contrato de flota, aunque no sea
   una copia literal de `templates/product/AGENTS.md`.
3. Cualquier otro repositorio sigue sujeto a la regla general: caller por SHA y
   contrato de flota copiado o enlazado desde la plantilla.

La excepción se selecciona por identidad del host (`canon_host`), no por una
lista manual de rutas ni por un flag de conveniencia.

## Consecuencias

- Se eliminan falsos negativos en la auditoría del host sin abrir una excepción
  genérica para productos.
- El evaluador P1 necesita leer `fleet.yaml` y comparar el nombre del repo.
- Un repo consumidor que copie el nombre del host no hereda la excepción: la
  regla exige además ser el origen de los reutilizables.

## Prioridad

**P1**: desbloquea la auditoría del host en el cierre del DoD; no cambia el
producto que consumen terceros.

## Checklist de implementación

- [x] ADR con la regla de equivalencia y su clave de selección.
- [x] Evaluador de readiness: `tools/readiness/host_rules.py` lee `canon_host` y los adaptadores `structure`/`ci-gate` aplican la regla solo al host.
- [x] Test de regresión: host pasa P1; un repo consumidor sin caller falla.
- [x] Enlazar la regla desde `docs/architecture/decisions/README.md`.

## Alternativas

- **Excepción manual por ruta:** se descarta porque deriva y no es verificable.
- **Copiar el contrato dentro del host:** se descarta porque duplica el canon y
  vuelve a introducir dos fuentes de verdad.
- **No auditar el host:** se descarta porque oculta la deuda que el DoD exige
  cerrar.

## Relacionados

- [README de ADRs](README.md)
- ADR-0013 (ci-gate)
- `config/readiness/fleet.yaml`
- `templates/product/AGENTS.md`
