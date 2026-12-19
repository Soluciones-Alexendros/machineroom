# Setup local

### Propósito de este documento

- **Objetivos:** Cómo clonar y dejar el repo listo para el primer PR (canon o producto).
- **Estructura:** Esta meta-sección → setup de este canon → setup de producto por stack → hooks recomendados.
- **Contenido a integrar según contexto:** En producto, deja un solo camino (el del stack). Sustituye versiones (Node/pnpm, MSRV). Si naciste de la plantilla, declara comandos reales o usa el bootstrap ([templates/product/](../../templates/product/), [ADR-0016](../architecture/decisions/ADR-0016-autoworkspace-host-del-canon.md)). Nunca commitees `.env`.

## Este canon

```bash
git clone https://github.com/Soluciones-Alexendros/machineroom.git
cd machineroom
uv sync --project tools
npm ci
make validate
make test
make smoke
```

Dependencias: `git`, `bash`, `make`, `uv`, Python 3.12, Node y `npm`.

### Checkout vs release instalada

Este checkout **no incluye** el binario `mr`: la ruta Rust se construye o se instala
desde una release. `python3 tools/validate/*` y `run-validation.sh` funcionan con
`uv`; `mr` solo existe tras instalar una release (§ [install.md](../install.md)) o
compilarlo con `cargo build --release -p machineroom-runtime` en `runtime/`.

`run-validation.sh` ejecuta un **preflight** al inicio y falla en menos de 5 s si
falta `uv`, `cargo`, `node` o `gh`, indicando qué instalar. Para saltarlo en
entornos controlados: `MR_PREFLIGHT_SKIP=1`.

### Estado local vs plantilla

- Este checkout fuente **no versiona** `.machineroom/`. Las variables del canon
  viven en [`config/project.yaml`](../../config/project.yaml).
- En un **repo de producto**, `.machineroom/project.yaml` describe el producto y
  **se versiona**. `.machineroom/status.yaml` es estado local generado por
  `mr status` y las skills de pipeline. La plantilla vacía vive en
  [`templates/harness/status.yaml`](../../templates/harness/status.yaml).

## Repo de producto (cuando copies el estándar)

1. Clona el repo de producto, no este.
2. Copia `.env.example` → `.env` y rellena placeholders (nunca commits de `.env`).
3. Instala el toolchain del stack:
   - **TS:** Node 26 + pnpm (versión de `packageManager` en `package.json`), `pnpm install --frozen-lockfile`
   - **Rust:** toolchain estable / MSRV documentado, `cargo test`
   - **Infra:** las tools que liste el Makefile (`terraform`, `actionlint`, …)
4. Arranca con el comando del README del producto.
5. Antes del primer PR: `make lint && make test && make smoke`.

## Hooks (recomendado en P1)

Si el producto tiene pre-commit / gitleaks (patrón landing y zedazo), instálalos. Este canon no impone un framework de hooks; sí impone **no commitear secretos**.
