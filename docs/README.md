# Documentación

### Propósito de este documento

- **Objetivos:** Índice de la documentación del producto machineroom y del canon de flota alojado aquí ([ADR-0016](architecture/decisions/ADR-0016-autoworkspace-host-del-canon.md)).
- **Estructura:** Esta meta-sección → guías de producto → spikes → canon de flota → planes → raíz.
- **Contenido a integrar según contexto:** El README raíz presenta el producto; este índice solo navega `docs/`.

## Guías de producto

| Documento                                | Contenido                                                  |
| ---------------------------------------- | ---------------------------------------------------------- |
| [install.md](install.md)                 | Instalación, verificación, update, rollback y desinstalar  |
| [STANDARD.md](STANDARD.md)               | Contrato de `SKILL.md` (frontmatter, longitud, headings)   |
| [TAXONOMY.md](TAXONOMY.md)               | Dominios y tipos de skill                                  |
| [CONTRIBUTING.md](CONTRIBUTING.md)       | Puntero a la guía canónica en la raíz                      |
| [package-format.md](package-format.md)   | Artefactos de skill: `mr package`, esquema y garantías     |
| [plan-execution.md](plan-execution.md)   | Ejecutor nativo de `mr run PLAN` y capacidades del runtime |
| [ci.md](ci.md)                           | CI: `ci-gate`, release y matriz e2e                        |
| [pruebas-omarchy.md](pruebas-omarchy.md) | Batería local y pruebas manuales en Omarchy                |
| [release.md](release.md)                 | Circuito único de release, readiness y release-please      |

## Spikes

| Documento                                                | Contenido                                                           |
| -------------------------------------------------------- | ------------------------------------------------------------------- |
| [spikes/npm-distribution.md](spikes/npm-distribution.md) | npm, AUR y Homebrew como canales de distribución además de Releases |

## Canon de flota

| Documento                                                                | Contenido                                                            |
| ------------------------------------------------------------------------ | -------------------------------------------------------------------- |
| [REUTILIZACION.md](REUTILIZACION.md)                                     | Alinear un repo existente; crear desde `templates/product/`          |
| [architecture/overview.md](architecture/overview.md)                     | Diseño del canon                                                     |
| [architecture/diagrams/](architecture/diagrams/)                         | Diagramas D01–D04: fuentes JSON + `make diagrams` (HTML = artefacto) |
| [architecture/decisions/](architecture/decisions/)                       | ADRs (0001…0016)                                                     |
| [guides/](guides/)                                                       | Setup, estilo, tests                                                 |
| [runbooks/](runbooks/)                                                   | Deploy, rollback, secretos                                           |
| [runbooks/next-ola-actualizacion.md](runbooks/next-ola-actualizacion.md) | Pines de la ola Next 16.4.6                                          |
| [plan-template.md](plan-template.md)                                     | Cabecera NORMA DE FLOTA + esqueleto de plan-prompt                   |
| [GLOSARIO.md](GLOSARIO.md)                                               | Términos canónicos + bloque de terminología validado                 |
| [plans/](plans/)                                                         | Plan-prompts P1–P11 (Notion → `NOTION_POLICY_PAGE`)                  |
| [archives/](archives/)                                                   | Documentos históricos retirados (`skill-spec-v3`, `migration-v2-v3`) |

Política vigente: check único `ci-gate`, merge `gh pr merge --auto --squash`, **sin** exigir etiqueta `automerge` ([ADR-0012](architecture/decisions/ADR-0012-solo-dev-automerge-sin-revision.md), [ADR-0013](architecture/decisions/ADR-0013-check-unico-ci-gate.md)).

## Raíz del repo

- [CONTRIBUTING.md](../CONTRIBUTING.md) — cómo contribuir
- [ARCHITECTURE.md](../ARCHITECTURE.md) — pipeline, capas canon/CI
- [CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md) — conducta de la comunidad
- [SECURITY.md](../SECURITY.md) — divulgación de vulnerabilidades
- [AGENTS.md](../AGENTS.md) — contrato de enrutado + flota
- [templates/product/](../templates/product/) — esqueleto P0/P1 de producto
