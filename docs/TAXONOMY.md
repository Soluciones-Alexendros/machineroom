# Skill taxonomy

18 skills in 5 domains. The `metadata.domain` frontmatter field reflects this table, and the name prefix is the domain (normative, not advisory). The taxonomy is closed: every new skill must fit an existing domain or propose a new one in the PR (see CONTRIBUTING.md).

<!-- SKILL-INDEX:START -->

| Skill                        | Domain  | Description                                                                                                                                                                                                                                                                                                                                  |
| ---------------------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `local-maintenance`          | local   | Linux host maintenance: hygiene, updates, package/cache/log cleanup, orphans, boot and resource tuning, health KPIs on Arch-family, Debian or RHEL. Use when auditing or servicing the local OS. Not for hardening or forensics (→ local-security).                                                                                          |
| `local-security`             | local   | Defensive Linux host security: posture, auth logs, CVEs, sysctl/SSH hardening, AppArmor/SELinux, auditd, fail2ban. Use when asked to audit or harden the host. Not for code vulnerabilities (→ web-owasp) or cleanup (→ local-maintenance).                                                                                                  |
| `plan-agentic-loop`          | plan    | Autonomous pipeline on a local repo: build roadmap and specs, then loop analyze/build/debug until external Definition of Done checks pass or a hard limit hits. Use when asked to iterate autonomously to DoD. Not for human-gated specs (→ plan-specification) or one-shot readiness audits (→ project-definition-of-done).                 |
| `plan-spec-driven`           | plan    | Turn a vague idea into the best approved specification: short interview forms, current research, compared options, stop before implementing. Use when asked for a spec, SDD, technical design, ADR or acceptance criteria. Not for autonomous execution (→ plan-agentic-loop) or implementation (→ plan-testing).                            |
| `plan-specification`         | plan    | Write a structured specification before coding and split it into small verifiable tasks with acceptance criteria. Use when starting a project or feature, or when requirements are ambiguous or span modules. Not for one-line fixes (→ plan-testing).                                                                                       |
| `plan-testing`               | plan    | Plan and run an integrated test suite from the project as it stands: routes, functions, jobs, components and end-to-end flows with real assertions. Use when a change needs proof or coverage must reach a professional standard. Not for specs (→ plan-specification), releases (→ project-status) or host debugging (→ local-maintenance). |
| `project-architecture`       | project | Code architecture analysis: structure, dependencies, drift and refactoring opportunities. Use when reviewing how code is organized. Not for security review (→ web-owasp) or CVE audits (→ role-linux).                                                                                                                                      |
| `project-definition-of-done` | project | Probe a repository against Definition of Done criteria and produce a scored readiness report with prioritized next plans. Use when assessing readiness, DoD gaps or next steps. Not for writing specs (→ plan-specification) or the autonomous loop (→ plan-agentic-loop).                                                                   |
| `project-machineroom`        | project | Audit and improve machineroom itself: canon map, control plane, harnesses, migrations and self-change protocol. Use when self-auditing machineroom or planning a pipeline change. Not for generic architecture (→ project-architecture) or product status (→ project-status).                                                                |
| `project-status`             | project | Product status and close-out: branch, plans, uncommitted work and CI; health report, branch hygiene, then local gates, versioning, packaging and release. Use when asking where work stands or closing an increment. Not for specs (→ plan-specification), test plans (→ plan-testing) or machineroom self-audit (→ project-machineroom).    |
| `role-back`                  | role    | Backend role: APIs, persistence, jobs, deployments, robustness and app security, with cache, queue, rate-limit, storage and search patterns. Use when implementing server-side work. Not for host hardening (→ local-security), OWASP audits (→ web-owasp) or dependency SCA (→ role-linux).                                                 |
| `role-clean-code`            | role    | Clean Code role: expressive names, small functions, fewer smells and safe refactors in any language. Use when asked to clean up or refactor code. Not for architecture assessments (→ project-architecture), test audits (→ plan-testing) or security reviews (→ web-owasp).                                                                 |
| `role-front`                 | role    | Frontend role: UI stability, browser compatibility, client state across routes and client/server contracts. Use when building or fixing frontend features or flows. Not for visual direction (external Impeccable skill), a11y/SEO (→ web-compliance) or performance (→ web-performance).                                                    |
| `role-linux`                 | role    | Linux application role: architecture, ABI/glibc compatibility, dependency and supply-chain audits, Debian and Arch/Omarchy packaging, build and install. Use when shipping or auditing a Linux app. Not for host maintenance (→ local-maintenance), hardening (→ local-security) or releases (→ project-status).                             |
| `web-compliance`             | web     | Web compliance audit: accessibility (WCAG 2.2 AA), GDPR/consent/cookies and SEO, with a scored PASS/FAIL matrix, verdict and RICE remediation plan. Use when auditing a site for a11y, legal or SEO. Not for performance (→ web-performance) or dependency scans (→ role-linux).                                                             |
| `web-design-system-audit`    | web     | Read-only audit of a repository's design system and style implementation (optionally its live site), with evidence, summary and a spec-ready handoff. Use when auditing design consistency or UI quality. Not for compliance (→ web-compliance), performance (→ web-performance) or full specs (→ plan-specification).                       |
| `web-owasp`                  | web     | OWASP code security review: injection, XSS, authn/authz, crypto, SSRF, secrets and misconfiguration. Use when reviewing code for vulnerabilities. Not for dependency CVEs (→ role-linux) or web compliance (→ web-compliance).                                                                                                               |
| `web-performance`            | web     | Web performance audit: Core Web Vitals, Lighthouse, TTFB, rendering strategy, HTTP/CDN caching and load optimization. Use when diagnosing frontend speed. Not for compliance (→ web-compliance) or backend load testing.                                                                                                                     |

<!-- SKILL-INDEX:END -->

## Closed sets (normative)

**Domain** (metadata.domain): `plan` | `local` | `project` | `web` | `role`

**Type** (metadata.type): `atomic` | `orchestrator` | `router` | `audit`

- `atomic`: single-capability skill, executed directly
- `orchestrator`: runs a multi-step workflow end to end
- `router`: dispatches to other skills (runs no domain logic itself)
- `audit`: read-only assessment producing findings and a remediation plan

## Rules

1. The `name` frontmatter field in `SKILL.md` is identical to the directory name.
2. The `metadata.domain` field reflects this table — the name prefix IS the domain (normative, not advisory): every skill is named `<domain>-<slug>` in kebab-case.
3. The `metadata.type` field is required and must be one of the closed set; `metadata.language` is `en`.
4. The `description` field declares scope and limits (`Use when` plus an exclusion clause) with cross-references (`→ other-skill`) where scopes overlap; every arrow target must exist.
5. Body has `## Overview` and `## When to Use`; skills bundling executables also have `## Tools` plus `scripts/tests/smoke_sh.sh`.

## Domain semantics (why a skill belongs where it does)

| Domain    | Owns                                                                                              | Does not own                                    |
| --------- | ------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| `plan`    | Method and artefacts of planning: specification, task decomposition, integrated-test plans        | The repo/product state, implementation surfaces |
| `project` | The repository or product as a unit: architecture, status/hygiene/release, machineroom self-audit | Methodology, per-surface implementation         |
| `role`    | An implementation surface: backend, frontend, clean code, Linux artifact engineering              | Host operation, release closure                 |
| `local`   | The host machine: maintenance and defensive security                                              | Application code or packaging                   |
| `web`     | Audit of a web surface: compliance, security review, performance                                  | Backend/frontend implementation                 |

A new skill goes in the domain that owns the _decision it makes_, not the domain
of the tooling it runs.

## Versioning signals

The catalog has these signals; the index embeds the product version instead of
carrying a version of its own:

| Signal          | Meaning                                                        | Where                                                                                                                        |
| --------------- | -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Product version | The published contract of the catalog (breaking = MAJOR)       | `package.json`, `CHANGELOG.md`, git tags                                                                                     |
| Index version   | Product version embedded in `skill-index.json` (single source) | `package.json`; written by `mr validate` (`runtime/src/catalog.rs`), snapshotted in `docs/architecture/skill-index-<v>.json` |
| Registry schema | Shape version of `skills/registry.yaml`                        | `schema_version` in `skills/registry.yaml`, generated by `tools/skill-index/generate.py`                                     |
| Skill version   | SemVer of one skill, bumped when that skill changes            | `metadata.version` in `SKILL.md`, enforced by `tools/version/bump.py --check`                                                |

A catalog-wide breaking change bumps the product to a new MAJOR and bumps every
touched skill with `bump.py`; the index never declares a version of its own: it
always embeds the current `package.json` version, and `mr validate` fails when
that manifest is missing or not SemVer.

## Generated index (`skill-index.json`)

`skill-index.json` is a gitignored artifact generated only by the Rust runtime:
`mr validate --root .` writes it, `mr validate --check-index` verifies it, and
`mr validate --print-index` prints the canonical bytes. `tools/skill-index/generate.py`
is a compatibility shim that delegates those operations to `mr`; without a
binary it reports `not_run` (exit 3) instead of running a second generator.

## Generated registry (`skills/registry.yaml`)

`skills/registry.yaml` is the committed registry of the catalog, generated from
the frontmatter of every `skills/*/SKILL.md` plus the real skill tree. Never edit
it by hand: regenerate it with `python tools/skill-index/generate.py` (the shim
keeps the YAML artifact natively because it has its own schema). The gate
fails when the committed file differs from the derived one
(`[catalog] registry desincronizado: ...`), and `generate.py --check-registry`
performs that check without rewriting.

```yaml
schema_version: 1 # registry shape version
skills:
  - name: plan-specification # = directory name
    version: "8.0.0" # metadata.version (skill SemVer)
    description: ... # same description as skill-index.json
    domain: plan # metadata.domain
    type: orchestrator # metadata.type
    compatibility: grok-build, claude-code, codex, opencode
    keywords: # clean list of metadata.keywords
      - plan-specification
    entry: skills/plan-specification/SKILL.md
    files: # every file of the skill tree, sorted by path
      - path: SKILL.md # relative to the skill directory
        sha256: 2a1582ee... # sha256 of the file bytes
        mode: "100644" # git mode: 100644 or 100755
```

Rules:

1. Order is stable — skills by `name`, `files` by `path` — and there are no
   timestamps, so two runs are byte-identical.
2. Local residue (`__pycache__/`, `.pytest_cache/`, `*.pyc`, `.archivado-*`, skill
   run outputs such as `clean-routine-*.json`, `audit-quick-*.json`,
   `proteccion-*.json|zip`, `*.log`, `*.tmp`, `*.bak`) is never listed.
3. Adding a skill is: directory + frontmatter + regenerate the registry.

## Enforced invariants

`tools/validate/skill_spec.py` fails the gate when:

- a `→ other-skill` arrow in the **body** (not only in `description`) names a skill outside the catalog;
- the intro prose of `README.md` or `docs/TAXONOMY.md` claims a skill count that differs from the generated catalog;
- a `role-*` mentioned in `AGENTS.md`, `README.md` or `skills/plan-specification/SKILL.md` is outside the `plan.schema.json` role enum, or the enum names a role with no skill.

`tools/workspace-router/run.py` refuses to route when the project `project.yaml`
declares a `handoff` that no longer resolves, and reports the documented
replacement. `mr doctor` reports the same as a `handoffs` check.
