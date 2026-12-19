# Architecture

### Propósito de este documento

- **Objetivos:** Describir el producto machineroom (pipeline agéntico), el árbol de skills y tools, las capas del canon/CI de flota, y cómo se valida.
- **Estructura:** Esta meta-sección → producto → árbol → pipeline → capas canon/CI → CI → supply chain.
- **Contenido a integrar según contexto:** Contratos de fase en `.machineroom/` (el directorio vivo; el legacy era `.autoworkspace/`); canon de flota en `docs/architecture/`, `stacks/` y `templates/product/`.

## Producto

**Machineroom** is an agentic pipeline for Soluciones-Alexendros, not a skill showcase. Operators route work through skills under `skills/` and declarative project status under `.machineroom/` (legacy project state lived in `.autoworkspace/`). There is no production web deploy: the deliverable is the skill catalog, validators, routers, and (from P11) the **fleet canon** previously hosted in `repo-standard`.

## Tree

| Path                            | Role                                                                   |
| ------------------------------- | ---------------------------------------------------------------------- |
| `skills/<name>/`                | One skill per folder; `SKILL.md` is the contract (no `execution.yaml`) |
| `tools/`                        | Routers, validators, versioning, execution layer                       |
| `runtime/`                      | Núcleo nativo Rust: `mr` y `mr-mcp` (release, doctor, router, audit)   |
| `tools/execution/registry.yaml` | Central execution SSOT (`run_registered` + approval)                   |
| `docs/`                         | Product docs + fleet ADRs, guides, runbooks, REUTILIZACION             |
| `docs/architecture/decisions/`  | ADR-0001… (fleet) + ADR-0016 (host) + ADR-0017 (execution)             |
| `docs/architecture/diagrams/`   | D01–D04: fuentes JSON (Archify); `make diagrams` → artefacto           |
| `stacks/`                       | CI callers per runtime (pin reusable by SHA)                           |
| `.github/workflows/`            | `ci.yml` + reusables + quality/validate/version/release                |
| `templates/product/`            | Product P0/P1 skeleton (copy into a new repo)                          |
| `templates/harness/`            | Scaffolding for `.machineroom/`                                        |

Eighteen skills in five domains: `plan`, `local`, `project`, `web`, `role`.

Domain semantics (normative for new skills): `plan` is methodology (spec, test
plan); `project` is the repo/product (architecture, status, self-audit); `role`
is an implementation surface (back, front, clean-code, linux); `local` is the
host; `web` is web-surface audit.

Not in this tree by decision: the optional [Herdr](https://herdr.dev) plugin
(terminal workspace surface). It is documented in `docs/herdr-plugin.md`, decided
in [ADR-0020](docs/architecture/decisions/ADR-0020-plugin-herdr-opcional.md)
(`Proposed`). The plugin tree is not kept on a branch; nothing in the pipeline
depends on it.

## Pipeline

```text
DEFINE → SCHEMAS → IMPLEMENT → VALIDATE → INTEGRATE → STATUS
```

Phase routing:

```bash
python tools/workspace-router/run.py --phase DEFINE --repo . --json
```

Three control-plane routers: `workspace-router` selects the phase handoff skill; the native `mr route` (wrapped by the grok-build `route_context` hook) selects a skill by intent plus Git/state context; `mr run` executes a saved plan natively (the Python orchestrator was retired in 11.3.0). `mr plan`/`mr run` execute `preparar`, `diagnosticar` and `auditar` without Python. Per-task role selection (`role-back`, `role-front`, `role-clean-code`, `role-linux`; visual direction via the external Impeccable skill) is mandatory when the surface matches; the phase router skill is only a fallback.

## Capas canon / CI

1. **Contrato de flota** — `templates/product/AGENTS.md` §1–8; este repo declara cumplimiento en `AGENTS.md`.
2. **ADRs** — `docs/architecture/decisions/` (ci-gate, squash auto-merge, SemVer del contrato, packaging).
3. **Reusables** — `.github/workflows/reusable-{node,rust,python,static}.yml` llamados por SHA desde `stacks/<stack>/ci.yml`.
4. **Caller local** — `.github/workflows/ci.yml` con job `ci-gate` (nombre exacto) que agrega pipeline, gates, validate y el resto de puertas del repo.
5. **Plantilla de producto** — `templates/product/` (sustituye «Use this template» de `repo-standard`).

## Continuous integration

| Workflow         | Job(s)                                                                                                                           | Role                                                           |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `ci.yml`         | `pipeline-*`, `canon`, `caller-reusable-path`, `gates`, `validate`, `diagrams` (path-filtered), security scanners, **`ci-gate`** | Único workflow de PR/push; check required `ci-gate` (ADR-0013) |
| `release.yml`    | `publish`, `provenance`                                                                                                          | Tag cut, GitHub Release y atestación on `main`                 |
| `security.yml`   | `mutation-pilot`                                                                                                                 | Schedule + `workflow_dispatch`; PR when the pilot paths change |
| `reusable-*.yml` | `quality`, `test`, `build`, `smoke`, `e2e`, `link-check`, `security` (según stack)                                               | Reusables llamados por SHA desde `stacks/<stack>/ci.yml`       |

Local equivalents: `make validate`, `make lint`, `make test`, `make smoke`.

## Supply chain

- Dependency version updates: [Renovate](.github/renovate.json) only.
- Dependabot may keep **security alerts** on; do not add `dependabot.yml` for version PRs.
- Actions pinned by commit SHA; workflow `permissions` are explicit.
