---
version: "1.0.0"
date: "2026-12-10"
status: "Proposed"
adr_id: "ADR-0026"
priority: "P0"
---

# ADR-0026: Contrato del binario único `mr`

**Fecha:** 2026-12-10
**Estado:** Proposed
**Prioridad:** P0

### Propósito de este documento

- **Objetivos:** Fijar la superficie pública del monolito Rust `mr` —binarios
  distribuidos, subcomandos, códigos de salida, JSON versionado y ciclo de vida de
  los shims— para que las fases M2–M12 implementen contra un solo contrato
  verificable.
- **Estructura:** Frontmatter → H1 → esta meta-sección → Contexto, Decisión,
  Consecuencias, Prioridad, Checklist, Alternativas, Relacionados.
- **Contenido a integrar según contexto:** Este ADR no acepta la retirada de
  `MR_CORE` (sigue gobernada por ADR-0025) ni autoriza publicación; solo define
  el contrato de CLI que las fases deben cumplir mientras ambas cosas sigan
  pendientes.

## Contexto

La operación del producto se reparte hoy entre `machineroom`,
`machineroom-install`, `scripts/install.sh`, `scripts/install-cursor.sh`,
`scripts/install-opencode.sh`, `scripts/bootstrap.sh` y `scripts/runtime-sync.sh`,
además de `tools/harness/*.py` y `packaging/arch/doctor.sh`. Cada entrada parsea
sus propios flags, emite sus propios mensajes y devuelve sus propios códigos de
salida. `mr` ya existe con dispatch, pero su superficie está incompleta: falta
`uninstall`, falta el alias `update` y convive con el fallback `MR_CORE=py`
(ADR-0025).

El epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160)
fija el objetivo: un solo binario que instale, actualice, diagnostique y repare
sin invocar Python, shell o Node. Sin un contrato escrito, las once fases de
M2–M12 divergen en flags, códigos y formato de salida, y los tests e2e dejan de
poder comparar comportamiento entre el núcleo Rust y el núcleo Python durante la
coexistencia.

## Decisión

1. **Distribución.** Se distribuyen dos binarios desde el mismo payload de
   release (`machineroom-<version>.tar.gz` + `SHA256SUMS` + atestación):
   `bin/mr`, que es la única entrada de operación, y `bin/mr-mcp`, que expone el
   servidor MCP. No se publica ningún entrypoint operativo que no sea `mr`.
2. **Superficie de subcomandos.** La superficie soportada es exactamente:
   `install`, `update`, `uninstall`, `doctor`, `diagnose`, `repair`, `verify`,
   `rollback`, `validate`, `status`, `plan`, `run`, `promote`, `review`, `route`
   y `plan-operation`. `mr --help` es la fuente de verdad de flags y uso; la
   documentación de comandos se verifica contra esa ayuda, no se mantiene a mano.
3. **Códigos de salida.** El contrato es común a todos los subcomandos:
   `0` éxito, `1` fallo operativo (incluye verificación o postvalidación
   fallida), `2` uso incorrecto (flag o combinación inválida, y shim retirado) y
   `3` fuera de catálogo o recurso no listo. Un subcomando no inventa códigos
   fuera de esta tabla.
4. **JSON estable.** Todo reporte emitido con `--json` incluye `schema_version`
   entero. El esquema de `mr doctor` se congela en M5 como contrato testeado; el
   resto de esquemas se versiona igual y un cambio incompatible sube
   `schema_version`, nunca se publica en silencio.
5. **Shims.** Los siete entrypoints legacy (`machineroom`, `machineroom-install`,
   `scripts/install.sh`, `scripts/install-cursor.sh`, `scripts/install-opencode.sh`,
   `scripts/bootstrap.sh`, `scripts/runtime-sync.sh`) pasan a ser shims. Durante
   v11 avisan por stderr con el comando `mr` equivalente y delegan en él,
   propagando su código de salida (decisión D3 del plan). En la siguiente major
   se retiran: salen con `2` y un mensaje de reemplazo, sin delegar.
6. **Coexistencia con `MR_CORE`.** Mientras ADR-0025 siga vigente, `mr` conserva
   la variable y el fallback Python. La superficie, los flags, los códigos y los
   esquemas de este ADR son idénticos en ambos núcleos: la paridad se mide con
   ese contrato, subcomando a subcomando, y la retirada de `MR_CORE` no cambia
   lo que el usuario invoca.
7. **Sin rutas paralelas.** `promote`, `review`, `route`, `status`, `plan`, `run`
   y `plan-operation` mantienen el contrato actual hasta que una fase lo
   reemplace de forma explícita; este ADR no los reabre.

## Consecuencias

- Una sola entrada documentada y testeable; los e2e comparan el mismo contrato
  entre núcleos y la ayuda no puede derivar de la implementación.
- Positivas: los proyectos consumidores dejan de depender de scripts concretos y
  los códigos de salida se pueden usar en automatización sin parsear texto.
- Trade-offs: los shims añaden una capa temporal que hay que probar (aviso,
  delegación y propagación de exit) y retirar en la siguiente major; mantener
  `schema_version` obliga a versionar cada esquema nuevo desde el primer día.

## Prioridad

**P0**: es el contrato que consumen todas las fases de M2–M12. Sin él, M3–M11
no pueden implementar ni comparar comportamiento, y la retirada de `MR_CORE`
(#171) no tendría criterio objetivo.

## Checklist de implementación

- [x] Redactar el ADR y enlazarlo en el índice de decisiones.
- [ ] Implementar `uninstall` y el alias `update` con los flags de la tabla de
      contrato del plan (#161).
- [ ] Congelar el esquema JSON de `mr doctor` y publicar su `schema_version`
      (#164).
- [ ] Convertir los siete entrypoints en shims con aviso por stderr, delegación
      y propagación de código de salida (#161, #170).
- [ ] Añadir tests de contrato: exit `0/1/2/3`, `schema_version` presente y
      `mr --help` como fuente de verdad.
- [ ] Retirar los shims con exit `2` en la siguiente major (D3).
- [ ] Cerrar la matriz de paridad por subcomando y retirar `MR_CORE` (#171,
      ADR-0025).

## Alternativas

- **Mantener los entrypoints legacy como implementaciones independientes:**
  descartado; perpetúa la duplicación de parsing y de códigos de salida que el
  epic #160 quiere eliminar.
- **Un binario por arnés:** descartado; multiplica el payload, la verificación y
  el rollback, y contradice el objetivo de una sola fuente.
- **Códigos de salida ad hoc por subcomando:** descartado; rompe la
  automatización y la comparación de paridad entre núcleos.
- **Retirar los shims ya en v11:** descartado; los consumidores necesitan una
  release de aviso antes de la retirada dura (D3).

## Relacionados

- [ADR-0022](./ADR-0022-machineroom-runtime-rust.md) — núcleo Rust y binarios
  `mr`/`mr-mcp`.
- [ADR-0025](./ADR-0025-mr-core-py-vigente-hasta-paridad.md) — coexistencia
  `MR_CORE=py` vigente hasta paridad.
- [ADR-0027](./ADR-0027-formato-artefacto-skills.md) — inventarios y digests que
  `install`, `update`, `doctor` y `repair` consumen.
- [ADR-0028](./ADR-0028-migraciones-estado-versionadas.md) — migraciones de
  estado que `mr update` ejecuta.
- [Plan canónico v11.0](../../../tasks/plan-v11-monolito-rust-mr.md) — M2 y
  tabla de contrato de CLI.
- Epic [#160](https://github.com/Soluciones-Alexendros/machineroom/issues/160).
- Issue [#161](https://github.com/Soluciones-Alexendros/machineroom/issues/161)
  (CLI único y shims), [#162](https://github.com/Soluciones-Alexendros/machineroom/issues/162)
  (verify fail-closed) y [#163](https://github.com/Soluciones-Alexendros/machineroom/issues/163)
  (rollback atómico) fijan los caminos que usan estos códigos y esquemas.
- Issues [#164](https://github.com/Soluciones-Alexendros/machineroom/issues/164)
  (doctor), [#165](https://github.com/Soluciones-Alexendros/machineroom/issues/165)
  (diagnose/repair/verify), [#166](https://github.com/Soluciones-Alexendros/machineroom/issues/166)
  (auto-update) y [#170](https://github.com/Soluciones-Alexendros/machineroom/issues/170)
  (adaptadores nativos).
- Issue [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171)
  — retirada del núcleo Python y host-ops nativas.
- [Matriz de paridad `MR_CORE`](../mr-core-parity.md).
