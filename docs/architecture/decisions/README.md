# Decisiones de arquitectura (ADR)

### Propósito de este documento

- **Objetivos:** Índice del registro de ADRs del canon (y, en un producto, de las decisiones de _ese_ sistema).
- **Estructura:** Esta meta-sección → estados del ciclo → tabla ID/título/estado/prioridad → cómo añadir una.
- **Contenido a integrar según contexto:** En producto, vacía la tabla y lista solo ADRs del producto. Enlaza los ADRs del canon que adoptes (`canon machineroom ≥8.0.0`). No copies el contenido de ADR-0001…0016: son del meta-estándar.

Registro de decisiones del canon. Estados: **Proposed** → **Accepted** → **Superseded** / **Deprecated**.

Prioridad: **P0** (hacer pronto) · **P1** (después de P0). Un ADR puede estar Accepted (política cerrada) con checklist de implementación aún abierto.

## Índice

| ID                                                                  | Título                                            | Estado                         | Prioridad |
| ------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------ | --------- |
| [ADR-0001](./ADR-0001-canon-repo-standard.md)                       | Canon de flota (host original repo-standard)      | Superseded in part by ADR-0016 | —         |
| [ADR-0002](./ADR-0002-proteccion-metadatos-como-codigo.md)          | Protección y metadatos como código                | Accepted                       | P0        |
| [ADR-0003](./ADR-0003-job-build-y-required-checks.md)               | Cuándo el job `build` es required                 | Superseded by ADR-0013         | P0        |
| [ADR-0004](./ADR-0004-renovate-org-y-dependabot.md)                 | Renovate org y política Dependabot                | Accepted                       | P0        |
| [ADR-0005](./ADR-0005-secret-scanning-org.md)                       | Secret scanning / push protection org             | Accepted                       | P0        |
| [ADR-0006](./ADR-0006-reviews-por-perfil.md)                        | Reviews por perfil y `automerge` (retirada)       | Superseded by ADR-0012         | P1        |
| [ADR-0007](./ADR-0007-coverage-gate-opcional.md)                    | Coverage ≥70% como gate opcional                  | Proposed                       | P1        |
| [ADR-0008](./ADR-0008-snippets-reales-post-oleada.md)               | Snippets Astro y Python skills                    | Proposed                       | P1        |
| [ADR-0009](./ADR-0009-scorecard-cumplimiento-p0.md)                 | Scorecard P0 rojo/ámbar/verde                     | Proposed                       | P1        |
| [ADR-0010](./ADR-0010-semver-contrato-estandar.md)                  | SemVer del contrato del estándar                  | Proposed                       | P1        |
| [ADR-0011](./ADR-0011-bootstrap-desde-plantilla.md)                 | Bootstrap al usar la plantilla                    | Superseded by ADR-0016         | P1        |
| [ADR-0012](./ADR-0012-solo-dev-automerge-sin-revision.md)           | Solo-dev con IA: auto-merge sin revisión          | Accepted                       | P0        |
| [ADR-0013](./ADR-0013-check-unico-ci-gate.md)                       | Check único `ci-gate`                             | Accepted                       | P0        |
| [ADR-0014](./ADR-0014-release-please-y-packaging-por-stack.md)      | Versionado release-please + packaging por stack   | Accepted                       | P1        |
| ADR-0015                                                            | _Reservado: flujo plan/\* en dos fases_           | Reservado (sin fichero)        | P0        |
| [ADR-0016](./ADR-0016-autoworkspace-host-del-canon.md)              | autoworkspace es el host del canon                | Accepted                       | P0        |
| [ADR-0017](./ADR-0017-centralizacion-execution-min-priv.md)         | Centralización de execution y mínimo privilegio   | Accepted                       | P1        |
| [ADR-0018](./ADR-0018-rename-a-machineroom.md)                      | Rename a machineroom y compatibilidad legacy      | Accepted                       | P1        |
| [ADR-0019](./ADR-0019-catalogo-v9-14-skills.md)                     | Catálogo v9: reestructuración a 14 skills         | Accepted                       | P0        |
| [ADR-0020](./ADR-0020-plugin-herdr-opcional.md)                     | Plugin de Herdr como superficie opcional          | Proposed                       | P1        |
| [ADR-0021](./ADR-0021-catalogo-v10.1-18-skills.md)                  | Catálogo v10.1: expansión aditiva a 18 skills     | Accepted                       | P0        |
| [ADR-0022](./ADR-0022-machineroom-runtime-rust.md)                  | Núcleo Rust para Machineroom en Linux             | Accepted                       | P0        |
| [ADR-0023](./ADR-0023-readiness-contracts-pr-release.md)            | Readiness, contratos y PR de release              | Accepted                       | P0        |
| [ADR-0024](./ADR-0024-equivalencia-p1-host.md)                      | Equivalencia P1 host                              | Accepted                       | P1        |
| [ADR-0025](./ADR-0025-mr-core-py-vigente-hasta-paridad.md)          | `MR_CORE=py` vigente hasta paridad                | Superseded                     | P0        |
| [ADR-0026](./ADR-0026-contrato-binario-unico-mr.md)                 | Contrato del binario único `mr`                   | Proposed                       | P0        |
| [ADR-0027](./ADR-0027-formato-artefacto-skills.md)                  | Formato de artefacto de skills                    | Proposed                       | P0        |
| [ADR-0028](./ADR-0028-migraciones-estado-versionadas.md)            | Migraciones de estado versionadas                 | Proposed                       | P1        |
| [ADR-0029](./ADR-0029-orquestador-python-herramienta-desarrollo.md) | Orquestador Python como herramienta de desarrollo | Proposed                       | P2        |
| [ADR-0030](./ADR-0030-canal-distribucion-github-releases.md)        | GitHub Releases como único canal de distribución  | Accepted                       | P2        |
| [ADR-0031](./ADR-0031-python-alcance-v12.md)                        | Alcance de Python en v12                          | Accepted                       | P2        |
| [ADR-0032](./ADR-0032-fuente-unica-por-concepto.md)                 | Fuente única por concepto de instrucción          | Accepted                       | P3        |
| [ADR-0033](./ADR-0033-catalogo-unico-en-claude.md)                  | Catálogo único en `.claude` para los tres agentes | Accepted                       | P1        |

> **Hueco ADR-0015:** el número quedó reservado para «flujo plan/* en dos fases» y
> nunca se escribió el fichero. No se perdió ni se renumeró: el flujo sigue vivo en
> `docs/GLOSARIO.md` y en las reglas de `project-status`. Se mantiene el hueco para no
> invalidar referencias históricas. `tools/validate/adr_index.py` valida la secuencia.

## Cómo añadir una

1. Copia [template.md](./template.md) a `ADR-NNNN-titulo-kebab.md`.
2. Incluye la meta-sección «Propósito de este documento», **Prioridad** (P0/P1) y **Checklist de implementación**.
3. Enlázala en esta tabla.
4. Si sustituye a otra, marca la antigua como Superseded y apunta aquí.
5. Resume el impacto en `CHANGELOG.md` `[Unreleased]` si cambia el contrato de flota.
