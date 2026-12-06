---
version: "1.0.0"
date: "2026-12-05"
status: "Accepted"
adr_id: "ADR-0022"
priority: "P0"
---

# ADR-0022 · Núcleo Rust para Machineroom en Linux

**Fecha:** 2026-12-05
**Estado:** Accepted
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Registrar la decisión de migrar el núcleo de Machineroom a Rust y delimitar las condiciones para cambiar el runtime predeterminado.
- **Estructura:** Contexto, decisión, consecuencias, prioridad y criterios de implementación.
- **Contenido a integrar según contexto:** Los objetivos y pruebas pendientes se mantienen en el plan canónico.

## Contexto

Cada harness requiere integración y pruebas propias. El operador necesita compartir un runtime verificable y recuperar una release anterior sin perder sus enlaces ni el estado de proyecto. El kernel de Linux proporciona las capacidades de aislamiento previstas para la ejecución registrada.

## Decisión

Adoptar la opción B del plan. Entregar `mr` y `mr-mcp` en Rust para Linux y migrar cada entrada tras demostrar paridad. Conservar Python como vía de coexistencia y para los scripts de dominio de las skills. El instalador conserva el diario de activación, el bloqueo y las rutas XDG compartidas. MCP usa stdio y un socket Unix local autenticado mediante UID.

Las operaciones mutadoras se habilitan por perfil del registry y requieren las capacidades de aislamiento verificadas por el runner. El ejecutor rechaza las operaciones cuyo perfil o capacidades falten. La entrega de `mrd` requiere una necesidad reproducible de serialización o política que el runtime actual no pueda resolver.

## Consecuencias

- La instalación y el rollback pueden verificarse fuera del checkout y conservar la compatibilidad con los runtimes existentes.
- Durante la coexistencia, las pruebas comparan salidas, artefactos y transiciones entre ambos núcleos. Cada subcomando conserva la alternativa Python hasta demostrar paridad durante una release completa.

## Prioridad

**P0** para la conectividad, la activación verificable y el aislamiento de las operaciones registradas.

## Checklist de implementación

- [x] Compilar los binarios estáticos y verificar instalación, actualización y rollback.
- [ ] Completar `run PLAN` y pasar el corpus de paridad desde una instalación.
- [ ] Validar el sandbox en el kernel Arch objetivo y completar los perfiles registrados.
- [ ] Verificar MCP con los tres clientes y confirmar el canary nocturno.

## Alternativas

- Mantener los instaladores y la política por harness prolonga la duplicación.
- Reescribir todo el catálogo en Rust amplía el coste de migración sin mejorar por sí mismo el camino de ejecución.

## Relacionados

- [Plan canónico de Machineroom Runtime 10](../../../tasks/plan-runtime-rust-arch.md)
- [ADR-0017 · Centralizar la ejecución](./ADR-0017-centralizacion-execution-min-priv.md)
