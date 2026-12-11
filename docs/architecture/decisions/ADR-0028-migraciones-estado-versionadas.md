---
version: "1.0.0"
date: "2026-12-10"
status: "Proposed"
adr_id: "ADR-0028"
priority: "P1"
---

# ADR-0028: Migraciones de estado versionadas

**Fecha:** 2026-12-10
**Estado:** Proposed
**Prioridad:** P1

### Propósito de este documento

- **Objetivos:** Fijar cómo evolucionan los formatos de estado del producto
  (`.machineroom/project.yaml`, `status.yaml`, manifiestos y registro de skills)
  sin romper proyectos existentes: migraciones versionadas, idempotentes,
  reversibles y con copia previa obligatoria.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Este ADR cubre el formato del estado,
  no el contenido de cada proyecto; la actualización de binarios y el delta de
  descarga se rigen por ADR-0026 y el plan de M7.

## Contexto

`mr update` sustituirá a `runtime-sync --latest` y pasará a escribir en
instalaciones existentes. En ellas conviven `.machineroom/project.yaml` y
`status.yaml` de proyectos, `.runtime-manifest.json` y el manifiesto por arnés
(ADR-0027). Cualquier cambio de formato —un campo nuevo, un renombrado, un
`esquema_version` distinto— aplicado a ciegas sobre esos ficheros rompe el
proyecto del operador o deja un estado que `mr doctor` no sabe interpretar.

Hoy no existe un mecanismo versionado de migración: los cambios se aplican donde
se leen, sin registro de qué versión tenía el fichero ni posibilidad de volver
atrás. El plan v11.0 identifica M7 como la mayor novedad estructural y el riesgo
explícito de romper `project.yaml`/`status.yaml` si las migraciones no son
idempotentes.

## Decisión

1. **Migraciones versionadas.** Todo cambio de formato de
   `.machineroom/project.yaml`, `status.yaml`, los manifiestos de instalación y
   `skills/registry.yaml` se implementa como una migración con identificador y
   `schema_version` de origen y destino. La versión de un fichero solo avanza
   aplicando su migración; no se reescribe el formato al vuelo al leerlo.
2. **Idempotencia y reversibilidad.** Aplicar dos veces la misma migración deja
   el mismo resultado. Cada migración declara su operación inversa cuando la
   semántica lo permite; si no existe inversa, la copia previa es la única vía de
   vuelta y así se documenta.
3. **Ejecución en `mr update`.** `mr update` aplica las migraciones pendientes en
   orden **antes** de la postvalidación (`mr verify`/`mr doctor`). Si una
   migración falla, la actualización se aborta, no se continúa con el estado a
   medias y no se declara éxito.
4. **Copia y rollback obligatorios.** Está prohibido migrar sin copia o rollback
   disponible. Antes de tocar el estado se guarda una copia recuperable y se
   registra en el journal de activación (M4); `mr rollback` restaura runtime y
   estado. Si no se puede garantizar la copia, la migración no se ejecuta
   (fail-closed, exit `1`).
5. **Validación posterior.** `mr doctor` valida que el `schema_version`
   resultante es el soportado y que el estado es coherente. Una versión
   desconocida o superior es una desviación con severidad, no un fichero que se
   reescribe en silencio.
6. **Alcance del usuario.** La configuración de `~/.machineroom` del usuario no
   se migra de forma destructiva; solo se migra el estado de proyecto y los
   manifiestos, siempre con la copia del punto 4.
7. **Delta por digest, sin parches binarios.** La actualización compara digests
   por archivo con lo instalado (decisión D2) y descarga solo lo cambiado. Las
   migraciones actúan sobre el estado, no sobre binarios: no se usan parches
   binarios ni `bsdiff`.

## Consecuencias

- Positivas: actualizar un proyecto existente es predecible y reversible; la
  idempotencia se puede testear; `doctor` distingue «formato viejo pendiente de
  migrar» de «estado corrupto».
- Trade-offs: cada cambio de formato exige escribir y mantener su migración y su
  test; el update gana un paso que puede fallar y debe dejar rastro; el coste de
  mantener inversas crece con el tiempo y obliga a decidir cuándo basta la copia.

## Prioridad

**P1**: depende de los contratos P0 (ADR-0026 y ADR-0027) y del rollback atómico
de M4. Es imprescindible antes de habilitar `mr update --auto` sobre proyectos
reales, pero no bloquea la definición del binario ni del paquete de skills.

## Checklist de implementación

- [x] Redactar el ADR y enlazarlo en el índice de decisiones.
- [ ] Definir el registro de migraciones y el `schema_version` de cada formato
      (#166).
- [ ] Implementar el runner de migraciones con idempotencia, orden y aborto
      limpio en `mr update` (#166).
- [ ] Integrar la copia previa y el journal de activación antes de migrar
      (#163, #166).
- [ ] Validar el `schema_version` resultante en `mr doctor` y clasificar la
      desviación (#164).
- [ ] Tests de migración idempotente, de fallo con rollback y de versión
      desconocida (#166).
- [ ] Documentar la política de downgrade y la relación con
      `--allow-downgrade`.

## Alternativas

- **Migración perezosa al leer:** descartada; reparte la escritura por todo el
  código, impide un rollback único y rompe la idempotencia.
- **Reescribir el fichero sin versión:** descartado; no hay forma de saber qué
  formato tenía ni de volver atrás.
- **Parches binarios (`bsdiff`) para el delta:** descartado por D2; el delta por
  digest es más simple de verificar y no necesita aplicar parches.
- **Migrar sin copia y confiar en el journal:** descartado; el journal protege
  la activación del runtime, no sustituye una copia del estado del proyecto.

## Relacionados

- [ADR-0022](./ADR-0022-machineroom-runtime-rust.md) — runtime, journal de
  activación y rollback.
- [ADR-0025](./ADR-0025-mr-core-py-vigente-hasta-paridad.md) — retirada del
  núcleo Python que hoy aplica cambios de formato sin versión.
- [ADR-0026](./ADR-0026-contrato-binario-unico-mr.md) — `mr update`, `rollback`,
  `doctor` y códigos de salida que ejecutan y validan las migraciones.
- [ADR-0027](./ADR-0027-formato-artefacto-skills.md) — manifiestos, registro y
  digests que la migración debe preservar.
- [Plan canónico v11.0](../../../tasks/plan-v11-monolito-rust-mr.md) — M7 y la
  decisión D2 (delta por digest).
- Epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160).
- Issues [#161](https://github.com/Soluciones-Alexendros/machineroom/issues/161)
  (CLI único) y [#162](https://github.com/Soluciones-Alexendros/machineroom/issues/162)
  (verificación previa) enmarcan el camino de actualización.
- Issues [#163](https://github.com/Soluciones-Alexendros/machineroom/issues/163)
  (rollback atómico), [#164](https://github.com/Soluciones-Alexendros/machineroom/issues/164)
  (doctor) y [#165](https://github.com/Soluciones-Alexendros/machineroom/issues/165)
  (diagnose/repair/verify) sostienen la copia y la postvalidación.
- Issue [#166](https://github.com/Soluciones-Alexendros/machineroom/issues/166)
  — autoactualización, delta por digest y migraciones versionadas.
- Issues [#167](https://github.com/Soluciones-Alexendros/machineroom/issues/167)
  (registro de skills) y [#169](https://github.com/Soluciones-Alexendros/machineroom/issues/169)
  (skills como artefactos) definen los formatos que migran.
- Issue [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171)
  — cierre de la ruta Python y host-ops nativas.
