# Canon de flota (resumen)

Fuente de verdad **en este repo** (host: [ADR-0016](../../../docs/architecture/decisions/ADR-0016-autoworkspace-host-del-canon.md)).
Enlaza estas rutas del checkout de machineroom; no copies este resumen a un producto.

| Pieza | Ruta |
| --- | --- |
| Producto y capas canon/CI | [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) |
| Diseño del estándar | [`docs/architecture/overview.md`](../../../docs/architecture/overview.md) |
| ADRs (tabla y estados vigentes) | [`docs/architecture/decisions/`](../../../docs/architecture/decisions/) |
| Alinear un repo existente | [`docs/REUTILIZACION.md`](../../../docs/REUTILIZACION.md) |
| Plantilla de producto | [`templates/product/`](../../../templates/product/) |
| Callers CI | [`stacks/`](../../../stacks/) |
| Reusables | [`.github/workflows/reusable-*.yml`](../../../.github/workflows/) |

## Reglas que se aplican siempre

- Repo nuevo: `gh repo create … && cp -a templates/product/. <repo>/` (ADR-0016).
- Merge de flota: `gh pr merge --auto --squash`; required check único `ci-gate`
  ([ADR-0012](../../../docs/architecture/decisions/ADR-0012-solo-dev-automerge-sin-revision.md),
  [ADR-0013](../../../docs/architecture/decisions/ADR-0013-check-unico-ci-gate.md)).
  **No** exijas la etiqueta `automerge`.
- Estilo y tooling por lenguaje: [coding-standards.md](coding-standards.md). Pirámide CI
  (`quality`/`test`/`build`/`smoke`/`e2e`): [testing.md](testing.md).
