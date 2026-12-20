# Machineroom

### Propósito de este documento

- **Objetivos:** Presentar el pipeline, el catálogo de 18 skills y apuntar a la instalación en los arneses.
- **Estructura:** Esta meta-sección → qué es el producto → inicio rápido → skills por dominio → nomenclatura → validación.
- **Contenido a integrar según contexto:** El canon de flota vive en este mismo repo (`docs/architecture/`, `stacks/`, `templates/product/`). Este README presenta el producto y apunta al índice del canon.

**Machineroom** coordina el trabajo de agentes de Soluciones-Alexendros (MIT) desde la especificación hasta la integración, con esquemas, pruebas y estado versionado. También es el **host público del canon de flota** (antes `repo-standard`).

Versión **12.1.13**. 18 skills en 5 dominios (`plan`, `local`, `project`, `web`, `role`). Nombres y contenido de skills en inglés; conversaciones en español.

**Deps:** version-updates vía [Renovate](.github/renovate.json) (Dependabot Alerts de seguridad pueden quedar ON). App Renovate en la org es prerrequisito humano.

## Inicio rápido

**Instalación.** `mr install` verifica checksum, atestación e inventario de la release,
materializa el runtime único (activo en
`${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`, con `~/.machineroom` como
alias) y los paquetes de skill de cada arnés con su manifiesto y digests; no crea
symlinks al checkout ni necesita `uv`. Python solo hace falta para los hooks de
grok-build (`--components full`, su valor por defecto). Los hooks de `claude-code`
usan `{runtime}/bin/mr hook --protocol claude` y no necesitan Python. `--components
skills` y Codex/OpenCode tampoco lo usan. El comando copiable, los
requisitos, la instalación por arnés, la verificación (`mr doctor`/`mr verify`), la
actualización (`mr update`), el rollback y la desinstalación están, solo, en
**[docs/install.md](docs/install.md)**.

La versión que encabeza este README corresponde al checkout, no necesariamente al
runtime instalado. `mr status` lee el estado del proyecto inicializado.

Con un `mr` instalado desde una release o compilado desde el checkout puedes preparar un plan para otro proyecto. `--out` crea un archivo nuevo que podrás revisar y ejecutar.

```bash
mr plan "prepara un cambio con pruebas" --repo ~/Work/mi-proyecto --out /tmp/plan-cambio.json
mr run /tmp/plan-cambio.json
```

| Intención                                                | Qué obtienes                                                                                                                                                                                     |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| «Prepara un cambio con pruebas para el inicio de sesión» | Propuesta de alcance y casos de prueba vinculada al commit observado. `mr run` usa Grok Build para producir un parche y guardar la evidencia.                                                    |
| «Audita el repositorio»                                  | Rutina nativa `auditar`: inventario y comprobación estructural P1 del proyecto sin modificarlo. `mr run` deja `scan.json` y `scan.md` en `${XDG_STATE_HOME:-~/.local/state}/machineroom/audit/`. |
| «Diagnostica la instalación de skills en Grok»           | Rutina nativa `diagnosticar`: digest del runtime instalado y validación de su catálogo.                                                                                                          |

Elige el agente con `--harness grok-build|codex|opencode`. Si mencionas uno en la intención, el CLI lo selecciona; si mencionas dos, pide aclaración. El valor predeterminado es Grok Build. Una intención que no sea de preparación, auditoría o diagnóstico termina con código 3 y un motivo.

El núcleo Rust es el único ejecutor: `install`, `update`, `doctor`, `diagnose`, `repair`,
`verify`, `validate`, `status`, `runtime-sync`, `rollback` y `mr run PLAN` no leen
`MR_CORE`. La variable se retiró en 11.0.0: definirla (cualquier valor, también `py` o
`rs`) es un error de uso con mensaje explícito y exit 2.
[#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171) está cerrada
([ADR-0025](docs/architecture/decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md) →
Superseded, [matriz de paridad](docs/architecture/mr-core-parity.md)). El detalle está en
[Puntos de entrada](#puntos-de-entrada).

Genera un plan de la rutina `preparar` con `mr plan "prepara un cambio con pruebas" --out PLAN`,
revísalo y ejecútalo con `mr run PLAN`. La ejecución requiere Git y Grok Build y funciona sin
Python ni `uv`. Si el proyecto todavía no tiene estado, `mr` lo
inicializa con el sandbox de Linux. La propuesta se verifica en un árbol Git temporal y queda
en un parche con evidencia y un manifiesto de integración. El árbol de trabajo original conserva
sus archivos. Las rutinas `auditar` y `diagnosticar` también tienen generador y ejecutor nativos (`mr plan "audita el repositorio"`); ninguna necesita un agente ni Python. Las operaciones de host bloqueadas a propósito se explican más abajo y en [docs/host-operations.md](docs/host-operations.md).

El primer perfil mutador ejecuta `mr run init --repo DIR` con bubblewrap, Landlock y
límites efectivos de cgroup. Para habilitar esa misma operación por MCP, el operador inicia
`mr-mcp --repo DIR --allow-init`. El wrapper legacy ya no bifurca por `MR_CORE`; delega
siempre en `mr`. El mismo sandbox publica archivos nuevos para `schema_write`,
`status_board`, `specify`, `plan`, `tasks` y `plan_self_change`. El comando acepta un
objeto JSON con `name` y `content` por stdin con `--params -`. MCP habilita esos seis
perfiles con `--allow-workspace`. `mr run local_gates|red_green|sbom_generate|package`
ejecuta recetas fijas de Make en una copia de archivos versionados, con red desactivada.
`mr review` verifica la evidencia de cambios preparados y la evidencia de operaciones de
host. `mr plan-operation` describe los requisitos de las operaciones de host y publicación
externa. `mr run` ejecuta las operaciones de host nativas (`create_snapshot`,
`validate_snapshot`, `clean_userspace_caches`, `clean_temp`, `hygiene`, `clean_package_cache`,
`clean_journal`, `clean_orphans`, `clean_needrestart`, `publish`) cuando el operador aprueba
el token HMAC del `plan_digest` en `MR_OPERATOR_APPROVAL` (clave del operador, ver [docs/host-operations.md](docs/host-operations.md)); las que reescriben el host físico
(`update_firmware`, `restore_snapshot`, `apply_hardening`, `install`) y la rutina compuesta
`clean_routine` siguen bloqueadas con motivo (`requires_real_host`, aprobación o handler
nativo ausente). `mr promote --apply` solo integra un parche verificado: no publica ni
fusiona.

[Informe de auditoría por subsistema](docs/auditoria-operacion.md)

## Configuración en Grok Build, Codex CLI y OpenCode CLI

Los tres arneses usan el catálogo del runtime activo, accesible también desde
`~/.machineroom`. Grok Build usa el layout compatible con Cursor (`.cursor/`) y recibe
skills, agents, hooks y rules; Codex y OpenCode reciben skills, y OpenCode además los
perfiles de agente. La instalación materializa directorios reales con manifiesto y digests
por archivo: no hay symlinks al checkout.

- Instalar, verificar, actualizar, revertir o desinstalar: [docs/install.md](docs/install.md).
- Componentes, manifiestos, digests y shims legacy:
  [docs/harness-setup.md](docs/harness-setup.md).
- Estado de integración por nivel (A/B/C) en cada arnés:
  [docs/harness-integration.md](docs/harness-integration.md).

### Puntos de entrada

`mr` es la única entrada operativa; `mr --help` es la fuente de verdad de flags. Los
shims de la v11 (`./machineroom`, `./machineroom-install`, `scripts/install*.sh`,
`scripts/bootstrap.sh`, `scripts/runtime-sync.sh`) se retiraron en la 12.0.0; la tabla de
equivalencias está en
[docs/install.md](docs/install.md#entry-points-retirados-en-1200).

Retirada de `MR_CORE` (completa en 11.0.0): ningún subcomando, incluido `mr run PLAN`,
lee la variable; definirla falla con exit 2. [#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171)
está cerrada con la matriz sin filas `py` y el ADR-0025 en Superseded
([mr-core-parity.md](docs/architecture/mr-core-parity.md),
[ADR-0025](docs/architecture/decisions/ADR-0025-mr-core-py-vigente-hasta-paridad.md)).

### Carpetas de arnés: versionadas vs generadas

`skills/` es el **único catálogo versionado**. Lo demás se materializa al instalar:

| Arnés      | En repo (versionado)                                                                | Generado al instalar                                            |
| ---------- | ----------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| Grok Build | `skills/`, `.cursor/agents/`, `.cursor/hooks/`, `.cursor/rules/`, `.cursor-plugin/` | `.cursor/skills/` (paquetes), componentes de arnés y manifiesto |
| Codex CLI  | `skills/`                                                                           | `.agents/skills/` (proyecto) o `~/.agents/skills/`              |
| OpenCode   | `skills/`                                                                           | `.opencode/skills/` o `${XDG_CONFIG_HOME}/opencode/skills`      |

Los paquetes se materializan como directorios reales con digest por archivo: no hay
symlinks al checkout. Detalle completo en
[docs/harness-setup.md](docs/harness-setup.md#formato-instalado).

Comprueba el enrutado con:

```bash
mr route "limpia mi sistema Arch" --top 3            # enrutado nativo por intención
mr route --context --repo . --json                   # con señales del estado del proyecto
python tools/workspace-router/run.py --phase DEFINE --repo . --json   # read-only route (canon: config/project.yaml)
```

`mr route` lee el catálogo del checkout o, desde un proyecto consumidor, el del runtime
instalado (`--catalog DIR` lo fija). `tools/skill-router/route.py` y el enrutador de fases
siguen en Python como herramientas de desarrollo del checkout.

La ejecución mutadora se declara en `tools/execution/registry.yaml` (schema validado). Las skills enlazan con `metadata.execution: <tool_id>` cuando aplica; las de tipo `audit` no tienen entrada. Mutación solo vía `run_registered` + aprobación. Migraciones del cierre verificable: `docs/verifiable-closure-migrations.md`. Autorreparación del runtime (`mr diagnose/repair/verify`): `docs/repair-contract.md`. Harnesses: `docs/harness-integration.md` (Grok Build, Codex y OpenCode, nivel A). [ADR-0017](docs/architecture/decisions/ADR-0017-centralizacion-execution-min-priv.md).

Plantillas de proyecto: `templates/harness/` → copiar a `<repo>/.machineroom/`.

Consulta `docs/harness-integration.md`, `docs/harness-setup.md` y `docs/routing.md`.

## Skills por dominio

18 skills en 5 dominios. La tabla la escribe el runtime nativo (`mr validate`) entre los marcadores; `tools/skill-index/generate.py` es un shim que lo invoca.

<!-- SKILL-INDEX:START -->

| Skill                        | Domain  | Description                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `local-maintenance`          | local   | Systematic Linux system maintenance with hygiene, updates, optimization and health KPIs. Use when auditing a Linux system, routine review, cleaning packages/caches/logs, orphan pacman/AUR, boot or resource optimization, OS health-check, or periodic maintenance of Arch/EndeavourOS/CachyOS/Debian/RHEL. Not for defensive security hardening or forensics (→ local-security).                                                                                                                                                              |
| `local-security`             | local   | Defensive Linux host security: posture, forensic record management, CVEs, sysctl/SSH hardening, AppArmor/SELinux, auditd and fail2ban. Use when the operator requests system security audit, host hardening or auth log review. Not for application code vulnerabilities (→ web-owasp) nor disk cleanup (→ local-maintenance).                                                                                                                                                                                                                   |
| `plan-agentic-loop`          | plan    | Run an industrial autonomous pipeline on a local repository: take context, auto-generate a professional roadmap and specifications, then execute a ReAct loop until external Definition of Done checks pass or a hard limit is reached. Use when the user wants continuous autonomous analyze / specify / build / debug cycles on a repo until DoD. Not for human-gated specification only (→ plan-specification) or one-shot readiness audits (→ project-definition-of-done).                                                                   |
| `plan-spec-driven`           | plan    | Squeeze a vague idea into the best approved specification, not the first draft. Interview with short forms, research current references, contrast options, and stop before any implementation. Use when the user asks for a spec, SDD, specification, technical design, feature plan, ADR or acceptance criteria. Not for autonomous industrial execution (→ plan-agentic-loop) or direct implementation (→ plan-testing).                                                                                                                       |
| `plan-specification`         | plan    | Write a structured specification before writing any code, then decompose it into small verifiable tasks with explicit acceptance criteria. Use when starting a project or feature, when requirements are ambiguous, or when the change touches multiple modules. Not for single-line fixes or typo corrections (→ plan-testing for implementation).                                                                                                                                                                                              |
| `plan-testing`               | plan    | Read the project as it stands, then produce and execute a complete integrated-test plan: every route, function, job, component and end-to-end flow covered by real, non-trivial tests with explicit expected behaviour. Use when planning or implementing test coverage, when a feature or bug fix needs proof, or when the suite must be brought to a professional standard. Not for writing the product spec (→ plan-specification), closing and releasing an increment (→ project-status) or production host debugging (→ local-maintenance). |
| `project-architecture`       | project | Code architecture verification and analysis. Use when analyzing code structure, dependencies, architectural drift, or refactoring opportunities. Not for security code review (→ web-owasp) nor SCA/CVE dependency audits (→ role-linux); minor implementation without architecture analysis uses role-* skills.                                                                                                                                                                                                                                 |
| `project-definition-of-done` | project | Inspect and probe a repository against Definition of Done criteria, produce a scored readiness report and prioritized next plans. Use when assessing project readiness, DoD status, gaps, or next steps to reach Done. Not for writing specifications (→ plan-specification) or running the autonomous pipeline (→ plan-agentic-loop).                                                                                                                                                                                                           |
| `project-machineroom`        | project | Audit and improve the machineroom system itself: canon map, control plane, harnesses, migrations and self-change protocol. Use when self-auditing machineroom, checking harness A/B/C drift, or planning an approved change to the pipeline. Not for generic architecture reviews (→ project-architecture); not for product status, hygiene or release closure (→ project-status).                                                                                                                                                               |
| `project-status`             | project | Product status orchestrator: read development state (branch, plans, uncommitted work, CI), report health and pending work, hygienise branches and uncommitted changes, then close the increment with local gates, versioning, packaging and publication. Use when asking about repo status, where work stands, cleaning up branches before continuing, or closing and releasing an increment. Not for spec authorship (→ plan-specification), test plans (→ plan-testing) or machineroom self-audit (→ project-machineroom).                     |
| `role-back`                  | role    | Specialist role for backend application work: data at rest and in motion, routes, deployments, robustness and application security. Includes patterns for cache/KV, queues, rate limiting, object storage and search. Use when implementing APIs, persistence, jobs or server-side integrations. Not for host hardening (→ local-security), OWASP code audit (→ web-owasp), or dependency SCA (→ role-linux).                                                                                                                                    |
| `role-clean-code`            | role    | Implements Clean Code principles to write expressive, maintainable software and refactor existing code safely in any language. Use when the operator asks for clean code, refactoring, meaningful names, smaller functions, fewer code smells, or cleanup of duplicated logic. Not for architecture-only assessments (→ project-architecture), test-suite audits (→ plan-testing), or security reviews (→ web-owasp).                                                                                                                            |
| `role-front`                 | role    | Specialist role for frontend application work: UI stability, browser compatibility, state coherence across routes, and clear communication contracts between client and server. Use when implementing or fixing frontend features, client state, routing surfaces or interaction flows. Not for visual direction or design tokens (external Impeccable skill), a11y/SEO audits (→ web-compliance), or performance audits (→ web-performance).                                                                                                    |
| `role-linux`                 | role    | Linux application engineering role: app architecture, ABI/glibc compatibility, dependency and supply-chain audits, Debian/Ubuntu and Arch/Omarchy packaging, build, deployment and installation. Use when building, packaging, shipping or auditing a Linux application or its dependencies. Not for host maintenance (→ local-maintenance), host hardening (→ local-security), release closure (→ project-status) or generic architecture review (→ project-architecture).                                                                      |
| `web-compliance`             | web     | Web compliance audit: accessibility (WCAG 2.2 AA / EN 301 549), legal (GDPR, Consent Mode v2, privacy policy, cookies), SEO on-page/off-page/SEM/analytics. PASS/FAIL/N/A matrix, weighted scoring, web compliance verdict POSITIVE/NEGATIVE/PARTIAL and remediation plan RICE. Use when auditing web compliance, dictating web compliance or remediation plan for SEO/accessibility/legal. Not for performance audits (→ web-performance) nor dependency scanning (→ role-linux).                                                               |
| `web-design-system-audit`    | web     | Read-only audit of the design system and style implementation quality of a single GitHub repository (and optional deployed website). Produce evidence-backed findings, executive summary, recommended action mode and a handoff ready for later specification work. Use when auditing design systems, style consistency or UI implementation quality. Not for accessibility/SEO/legal compliance (→ web-compliance), performance (→ web-performance) or writing a full specification (→ plan-specification).                                     |
| `web-owasp`                  | web     | Code security review (OWASP): injection, XSS, authn/authz, cryptography, SSRF, secrets and misconfiguration. Use when performing security review, OWASP or searching for vulnerabilities in this code. Not for dependency CVEs (→ role-linux) nor web compliance (→ web-compliance).                                                                                                                                                                                                                                                             |
| `web-performance`            | web     | Web performance audit: Core Web Vitals (LCP, INP, CLS), Lighthouse 12, TTFB/FCP, rendering (SSR/SSG/ISR/islands), caching HTTP/CDN, load optimization and technical frontend diagnosis. Use when performing performance audit, Lighthouse/CWV, load optimization, stability visual, caching or technical frontend diagnosis. Not for compliance audits (→ web-compliance) nor backend load testing.                                                                                                                                              |

<!-- SKILL-INDEX:END -->

Al iniciar un plan y antes de cada tarea o acción independiente, reevalúa el
alcance e invoca todos los roles aplicables. Las invocaciones anteriores no
cubren acciones posteriores; el trabajo mixto exige contratos y handoffs entre
roles.

## Nomenclatura y frontmatter

- Estructura plana: `skills/<nombre-de-la-skill>/SKILL.md`.
- El campo `name` es idéntico al nombre del directorio: `<dominio>-<slug>` en kebab-case. El prefijo es el dominio (normativo, no orientativo).
- El frontmatter lleva exactamente 6 claves: `name`, `description` (alcance y límites), `license: MIT`, `compatibility: "grok-build, claude-code, codex, opencode"`, `allowed-tools` y `metadata` con `author`, `version` (semver), `domain`, `type`, `keywords` y `language: en`. Opcional en metadata: `execution: <tool_id>` (referencia al registry central de `tools/execution/registry.yaml`).
- Conjunto cerrado de tipos: `atomic` (una sola capacidad) · `orchestrator` (flujo de varios pasos) · `router` (deriva a otras skills) · `audit` (evaluación de solo lectura con informe).
- Máximo de `allowed-tools` por tipo (mínimo privilegio; gate en `skill_spec.py`): `audit` → Read, Grep, Glob; `atomic` → Read, Write, Grep, Glob (+ Bash si muta); `orchestrator` → Read, Grep, Glob, Bash, Write; `router` → Read, Glob.

## Añadir una nueva skill

Crea un directorio de primer nivel (estructura plana, sin anidamiento):

```bash
mkdir -p skills/<nombre-de-la-skill>
```

Incluye `SKILL.md` con el frontmatter estándar:

```yaml
---
name: <nombre-de-la-skill>
description: >-
  Qué hace. Use when the operator requests it. Not for other families.
license: MIT
compatibility: "grok-build, claude-code, codex, opencode"
allowed-tools: "Read, Grep, Glob"
metadata:
  author: Soluciones-Alexendros
  version: 1.0.0
  domain: plan
  type: audit
  language: en
  keywords: <nombre-de-la-skill>
  # execution: <tool_id>  # opcional, referencia al registry central cuando aplica
---
```

Para skills mutadoras, usa el set permitido por tipo y, si hay ops en el registry, `metadata.execution: <tool_id>`.

El cuerpo debe incluir `## Overview` y `## When to Use`. Las skills que empaquetan scripts ejecutables también incluyen `## Tools` y `scripts/tests/smoke_sh.sh`.

## Referencias cruzadas

Las flechas (`→ otra-skill`) de las descripciones deben apuntar a una skill existente en este catálogo.

## Canon de flota

Este repositorio aloja el contrato P0/P1 de la flota. Índice rápido:

| Pieza                 | Ruta                                                                                                            |
| --------------------- | --------------------------------------------------------------------------------------------------------------- |
| ADRs                  | [`docs/architecture/decisions/`](docs/architecture/decisions/) (ADR-0001…; host: ADR-0016; execution: ADR-0017) |
| Reutilización         | [`docs/REUTILIZACION.md`](docs/REUTILIZACION.md)                                                                |
| Callers por stack     | [`stacks/`](stacks/)                                                                                            |
| Reusables CI          | [`.github/workflows/reusable-*.yml`](.github/workflows/)                                                        |
| Plantilla de producto | [`templates/product/`](templates/product/) — `gh repo create … && cp -a templates/product/. <repo>/`            |
| Glosario              | [`docs/GLOSARIO.md`](docs/GLOSARIO.md) — un término canónico por concepto                                       |

Norma de planes (plantilla en `docs/` + carpeta `docs/plans/`) llegan en T2. Rulesets como código llegan con P2/P10 (`rulesets/`).

## Validación

```bash
bash run-validation.sh
# o: make validate && make test && make smoke
```

Comprueba: esquema del frontmatter, cláusulas de alcance de las descripciones, canon de encabezados, paridad del catálogo entre carpetas, README y TAXONOMY, resolución de referencias y smoke tests.

El mapa completo de workflows, el gate único `ci-gate`, qué lanes bloquean el merge y la matriz e2e de instalación están en [`docs/ci.md`](docs/ci.md).
