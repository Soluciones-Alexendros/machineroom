---
version: "1.0.0"
date: "2026-12-09"
status: "Accepted"
adr_id: "ADR-0025"
priority: "P0"
---

# ADR-0025: `MR_CORE=py` vigente hasta paridad por subcomando

**Fecha:** 2026-12-09
**Estado:** Accepted
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Cerrar la contradicción sobre si `MR_CORE=py` está retirado; fijar
  una única verdad para código, README y planes, y la condición de retirada.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** No reabrir la decisión sin una matriz de
  paridad verde para el subcomando afectado.

## Contexto

`tasks/plan-machineroom-dod-rust.md` T4.4 afirmaba «Hecho: `MR_CORE=py` retirado».
El código dice lo contrario:

- `runtime/src/bin/mr.rs` (`match std::env::var("MR_CORE")`) enruta `py` al
  ejecutor Python y solo rechaza valores distintos de `py`/`rs`.
- `machineroom` y `machineroom-install` siguen bifurcando a Python por defecto.
- `README.md` documenta `MR_CORE=py` y `MR_CORE=rs` en la coexistencia.
- `tools/plan_runtime.py` y tests de compatibilidad siguen usando el núcleo Python.

El epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160) y la
issue [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171) sí
planifican retirar el núcleo Python, pero **después** de una matriz de paridad por
subcomando. Por tanto, en v10.2 la retirada es un objetivo, no un hecho consumado.

## Decisión

1. `MR_CORE=py` **sigue vigente** en v10.2. No se elimina todavía la rama
   `Ok("py") => python(...)` ni el fallback Python de los wrappers.
2. Se corrige T4.4 a **Pendiente (v11.0, #171)** y se documenta la matriz de paridad
   en `docs/architecture/mr-core-parity.md`.
3. Un valor inválido de `MR_CORE` sigue fallando con mensaje claro
   (`MR_CORE must be py or rs`) y exit distinto de cero.
4. La retirada de la variable se hará subcomando a subcomando, solo cuando su fila
   de paridad esté verde en CI durante una release completa; el cierre final es #171.
5. Cuando #171 cierre, este ADR pasa a **Superseded** y `MR_CORE` deja de leerse.

## Consecuencias

- Positivas: una sola verdad entre README, código y plan; nadie elimina el núcleo
  Python creyendo que ya no se usa; la paridad se exige antes de retirar.
- Trade-offs: la variable `MR_CORE` y el núcleo Python permanecen una major más;
  el gate de CI debe mantener la matriz de paridad para evitar deriva.

## Prioridad

**P0**: la contradicción afectaba a la salud del repo y a la planificación del
monolito Rust. Mantenerla bloqueaba decisiones de instalación y release.

## Estado en M12 (2026-12-10)

La retirada se ejecutó **solo** para los subcomandos con fila verde y test en
[`mr-core-parity.md`](../mr-core-parity.md): `status`, `doctor`, `validate`, `install`,
`runtime-sync` y `rollback`. En `runtime/src/bin/mr.rs` ya no existe `python()` ni la rama
`Ok("py") => python(...)`; `MR_CORE=py` falla con mensaje de retirada y exit 2. Los
wrappers raíz y `packaging/arch/doctor.sh` ya no consultan `MR_CORE`.

`MR_CORE=py` **sigue vigente únicamente** para `mr run PLAN`, que selecciona el ejecutor
Python de compatibilidad del plan (`runtime/src/plan_run.rs`). Mientras ese consumidor
exista, este ADR permanece **Accepted**: no se marca Superseded y #171 no se cierra en
este PR. El cierre absoluto exige una release completa con la matriz sin filas bloqueadas
y autorización explícita del operador.

## Checklist de implementación

- [x] Corregir T4.4 a Pendiente con enlace a #171.
- [x] Publicar `docs/architecture/mr-core-parity.md` con la matriz inicial.
- [x] Verificar que `MR_CORE=valor-inválido` falla con mensaje claro.
- [x] Cerrar las filas `status`, `doctor`, `validate`, `install`, `runtime-sync` y
      `rollback` y retirar su rama Python (M12, evidencia en `runtime/tests/parity.rs` y
      tests nativos).
- [x] Publicar host-ops nativas con aprobación, snapshot, alcance y evidencia
      (`runtime/tests/operator_host.rs`).
- [x] Registrar el estado real de M12 en este ADR y en
      [`mr-core-parity.md`](../mr-core-parity.md): retirada parcial hecha (seis
      subcomandos) y cierre pendiente de una release completa con la matriz sin filas
      bloqueadas de referencia y autorización del operador.
- [ ] Cerrar la fila de `mr run PLAN` y retirar su `MR_CORE=py` en una release completa.
- [ ] Cerrar #171 y marcar este ADR como Superseded (requiere autorización del operador).

## Alternativas

- **Retirar `MR_CORE=py` ya en v10.2:** descartado; rompe wrappers y tests de
  compatibilidad sin matriz de paridad verde y contradice el alcance de #171.
- **No documentar la contradicción:** descartado; deja el plan y el README mintiendo.

## Relacionados

- [ADR-0022](./ADR-0022-machineroom-runtime-rust.md) — núcleo Rust.
- Epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160).
- Issue [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171).
- `docs/architecture/mr-core-parity.md`.
