---
version: "1.0.0"
date: "2026-12-10"
status: "Proposed"
adr_id: "ADR-0027"
priority: "P0"
---

# ADR-0027: Formato de artefacto de skills

**Fecha:** 2026-12-10
**Estado:** Proposed
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Fijar el registro único de skills, el paquete instalable y los
  inventarios con digest por archivo, para que `mr install`, `update`, `doctor`,
  `diagnose` y `repair` operen sobre artefactos verificables y no sobre enlaces
  al checkout.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Este ADR define el formato; el
  catálogo y su contenido (qué skills existen) siguen en ADR-0021. La migración
  del formato de estado se rige por ADR-0028.

## Contexto

Hoy el catálogo tiene varias fuentes parciales: el frontmatter de cada
`SKILL.md`, el índice `skill-index.json` generado por
`tools/skill-index/generate.py`, las tablas de `README.md` y `docs/TAXONOMY.md`,
y los paquetes que produce `scripts/package-standalone-skill.sh`. La instalación
usa `scripts/lib/link-skills.sh` para crear symlinks al checkout, de modo que una
skill instalada deja de ser un artefacto: depende de que el checkout siga en su
ruta, no tiene digest propio y `repair` no puede saber qué archivo restaurar.

El plan v11.0 exige que la instalación materialice paquetes, que cada skill
tenga un `version` SemVer propia y que el digest verificado se registre y se
revalide. Sin un formato único, el registro, el índice y las tablas derivan entre
sí y la verificación no distingue una skill corrupta de una versión distinta.

## Decisión

1. **Registro único.** `skills/registry.yaml` con `esquema_version: 1` es la
   fuente única del catálogo. Se genera desde el frontmatter de cada `SKILL.md`
   y declara, por skill: `name`, `version` SemVer propia, `description`, `domain`,
   `type` y `compatibility`. Está commiteado y se regenera en `ci-gate`; editarlo
   a mano está prohibido.
2. **Derivados, no fuentes.** `skill-index.json` y las tablas de `README.md` y
   `docs/TAXONOMY.md` se derivan del registro. La CI regenera y falla si el
   resultado difiere del commiteado, de modo que la deriva es un error, no una
   revisión manual.
3. **Paquete de skill.** Una skill se publica como paquete con `SKILL.md`,
   `references/`, `scripts/` y `evals/`, y un digest por archivo con la forma
   `{path, sha256, mode}`. El paquete se versiona junto al monolito; su
   `version` SemVer es independiente de la del producto.
4. **Instalación materializada.** `mr install` copia los paquetes al destino del
   arnés; no crea symlinks al checkout. `mr uninstall` retira solo lo registrado
   y deja el destino sin restos. La instalación desde release y desde checkout
   produce el mismo layout.
5. **Inventarios verificables.** `machineroom.lock` es el inventario de la
   release (`{schema_version: 1, files: {path: [mode, sha256]}}`) y
   `.runtime-manifest.json` es el inventario de lo instalado (`schema_version`,
   `version`, digest global, digest por archivo, `origin` y manifiesto por
   arnés). El digest verificado al instalar o actualizar se registra en el
   manifiesto y `mr doctor` lo revalida; `mr diagnose` enumera las desviaciones
   y `mr repair` restaura solo lo desviado desde la release verificada.
6. **Mismo formato en todos los caminos.** Checkout, release, `repair` y los
   adaptadores de arnés (M11) consumen el mismo registro y los mismos digests;
   un adaptador no puede introducir un formato propio.

## Consecuencias

- Positivas: la instalación deja de depender del checkout; `doctor` y `repair`
  distinguen corrupción, versión distinta y archivo ausente; el catálogo tiene
  una sola fuente y la deriva se detecta en `ci-gate`.
- Trade-offs: el paquete duplica contenido en disco frente al symlink; el gate de
  regeneración añade un paso obligatorio al publicar una skill; cada archivo
  nuevo del paquete exige recalcular digests.

## Prioridad

**P0**: es la base de M8 y M10 y la condición para que `doctor`, `diagnose` y
`repair` (M5–M6) tengan algo verificable. Sin digests por archivo, la
autorreparación no puede ser selectiva ni auditable.

## Checklist de implementación

- [x] Redactar el ADR y enlazarlo en el índice de decisiones.
- [ ] Definir el esquema `skills/registry.yaml` v1 y el generador desde
      frontmatter (#167).
- [ ] Derivar `skill-index.json` y las tablas de `README.md`/`TAXONOMY.md`, con
      gate de deriva en `ci-gate` (#167).
- [ ] Empaquetar cada skill con `SKILL.md`, `references/`, `scripts/` y
      `evals/`, y digest `{path, sha256, mode}` (#169).
- [ ] Materializar paquetes en `mr install` y retirar los symlinks de
      `scripts/lib/link-skills.sh` (#169, #170).
- [ ] Registrar `machineroom.lock` y `.runtime-manifest.json`, y revalidar el
      digest en `mr doctor` (#162, #164, #165).
- [ ] Retirar `scripts/package-standalone-skill.sh` cuando el monolito cubra el
      empaquetado (#169).

## Alternativas

- **Mantener los symlinks al checkout:** descartado; la instalación no es un
  artefacto verificable, depende de una ruta externa y no permite `repair`
  selectivo.
- **Un paquete distinto por arnés:** descartado; duplica formato y digests y
  vuelve a abrir la deriva entre arneses.
- **Digest global por skill en vez de por archivo:** descartado; no permite
  detectar ni restaurar un único archivo corrupto, que es el caso de M6.
- **Editar el registro y el índice a mano:** descartado; reintroduce las fuentes
  paralelas que este ADR elimina.

## Relacionados

- [ADR-0021](./ADR-0021-catalogo-v10.1-18-skills.md) — catálogo vigente de 18
  skills; este ADR fija su formato, no su contenido.
- [ADR-0022](./ADR-0022-machineroom-runtime-rust.md) — binarios y verificación
  de release.
- [ADR-0025](./ADR-0025-mr-core-py-vigente-hasta-paridad.md) — retirada del
  tooling Python que hoy genera índice y empaqueta.
- [ADR-0026](./ADR-0026-contrato-binario-unico-mr.md) — subcomandos y códigos
  que consumen estos inventarios.
- [ADR-0028](./ADR-0028-migraciones-estado-versionadas.md) — migración del
  registro y de los manifiestos entre `esquema_version`.
- [Plan canónico v11.0](../../../tasks/plan-v11-monolito-rust-mr.md) — M8 y M10,
  y la sección «Formato de artefactos».
- Epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160).
- Issues [#162](https://github.com/Soluciones-Alexendros/machineroom/issues/162)
  (verificación fail-closed) y [#164](https://github.com/Soluciones-Alexendros/machineroom/issues/164)
  (doctor) consumen el digest registrado.
- Issues [#165](https://github.com/Soluciones-Alexendros/machineroom/issues/165)
  (diagnose/repair/verify), [#167](https://github.com/Soluciones-Alexendros/machineroom/issues/167)
  (registro único) y [#169](https://github.com/Soluciones-Alexendros/machineroom/issues/169)
  (skills como artefactos) implementan este formato.
- Issues [#168](https://github.com/Soluciones-Alexendros/machineroom/issues/168)
  (perfiles de agente) y [#170](https://github.com/Soluciones-Alexendros/machineroom/issues/170)
  (adaptadores nativos) derivan de este registro.
- Issue [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171)
  — cierre de la ruta Python de empaquetado e índice.
