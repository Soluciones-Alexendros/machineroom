# Soluciones-Alexendros Machineroom — Routing Contract

## Single sources (SSOT)

One concept, one file. The normative map is
[`docs/STANDARD.md` § Instruction sources](docs/STANDARD.md#instruction-sources-ssot);
`tools/validate/docs_ssot.py` fails when a concept is restated outside its owner.

- Skill authoring (frontmatter, description, body, progressive disclosure): [`docs/STANDARD.md`](docs/STANDARD.md).
- Taxonomy, domains, types, roles and catalog size: [`docs/TAXONOMY.md`](docs/TAXONOMY.md).
- Language rule and canonical vocabulary: [`docs/GLOSARIO.md`](docs/GLOSARIO.md).
- Install, update, rollback and verify commands per harness: [`docs/install.md`](docs/install.md); materialized format and native discovery: [`docs/harness-setup.md`](docs/harness-setup.md) and [`docs/harness-integration.md`](docs/harness-integration.md).
- Execution contract (mutation path, evidence gates, `allowed-tools`): [`docs/contracts/execution-contract.md`](docs/contracts/execution-contract.md).
- Fleet contract (`ci-gate`, squash auto-merge, `plan/*` flow, dependency policy): [`templates/product/AGENTS.md`](templates/product/AGENTS.md) §1–8.

This repository **complies with the fleet contract**; do not restate it here.

## Discovery

All skills live in `skills/<skill-name>/SKILL.md`. Flat layout, one folder per skill. Name == directory name. The checkout catalog is the only committed source; installed copies under harness targets are materialized packages, not the source.

## Mandatory Rule — every harness

Before ANY action, you MUST evaluate if a skill in `skills/` applies.

- Read each `SKILL.md` `name` and `description` (discovery phase).
- If user intent matches `description` or `metadata.keywords` or `triggers`, you MUST invoke the skill.
- Follow `SKILL.md` exactly, including reading its `references/` when instructed.
- Never skip required workflows.

## Lifecycle Enforcement (Machineroom pipeline)

Preprogrammed flow with per-project variables in `.machineroom/project.yaml`
(product repos) or `config/project.yaml` (this canon source checkout):

DEFINE (plan-specification) → SCHEMAS/TESTS (project-status) → IMPLEMENT (role-*) → VALIDATE (plan-testing) → INTEGRATE/STATUS (project-status)

Route a phase with:

```bash
python tools/workspace-router/run.py --phase DEFINE --repo . --json
```

Legacy `--bump` on the workspace router is rejected (`project-status`).

- Ambiguous "¿por dónde empiezo?" or "pon al día este proyecto" → project-status (loads/creates `.machineroom/`).
- Mix status+release ("audítalo y publícalo") → project-status observe stage, then its own close stage.
- WEB AUDITS → web-* (including `web-design-system-audit`) · LOCAL (local OS) → local-*.
- Additive plan/project skills (do **not** replace phase handoffs; `define` stays `plan-specification`): readiness / Definition of Done → `project-definition-of-done`; approval-gated SDD → `plan-spec-driven`; autonomous loop until DoD (no publish) → `plan-agentic-loop` then → `project-status`.
- At plan start and before EVERY task or independent implementation action, re-evaluate the scope and invoke all matching roles: backend/API/jobs → role-back; frontend/client routes → role-front; Linux app, packaging, dependencies, compatibility → role-linux; clean-code/refactoring → role-clean-code. Visual direction and design systems are external: use the Impeccable skill (`impeccable-design-polish`). Previous role invocations do not cover later actions. Mixed work requires explicit contracts and handoffs. The phase router's single skill is only a fallback, never a substitute for per-task role selection.
- Do not fire `local-maintenance`, `local-security` or `project-status` without an explicit operator request; use `/name` when needed.
- In Grok Build, invoke a skill by matching `description` or with `/<name>`; the harness has no `skill` tool, so do not ask for one.

## Operator workflow

- Closing BUILD (implementation complete): validate locally before syncing; commit without waiting for an explicit "commit"; open the PR the plan prescribes; local green must anticipate CI green.
- After opening the PR: squash auto-merge and branch deletion per fleet contract §5; subscribe `subscribe_github_ci` (head branch) and `subscribe_github_pr` (scope pr), state what you expect and end the turn — do not poll.
- Reviewing or attaching a plan does not authorize implementation or publication: commit, push, PR, merge, tag, release and host mutations require a specific order. When the plan excludes them, those limits prevail over the habitual BUILD close.
- One increment carries a single canonical plan (e.g. `tasks/plan-*.md`) as the source of truth; no parallel trackers (`SPEC.md`, `tasks/todo.md`) and no overwriting historical plans. Internal todos only mirror that document.
- Do not create language skills or new skill families; for language doubts or failures use Context7 / current official documentation.
- In gates and acceptance: never turn a missing dependency, skip or omission into PASS; use `blocked` / `not_applicable` / `not_run` with a reason. A mandatory `not_applicable` needs a verifiable rule.
- In multi-repo cohorts: one writer per product; no force-push; do not edit the plan file; classify dirty files and never discard unknown ones with `git checkout --` (leave and report them). Do not widen scope beyond the assigned cohort without an explicit operator request.

## Learned workspace facts

- Disposable copy, temp venv or temporary HOME is not a security sandbox for `local-*` scripts (they may touch absolute paths, process credentials or the network); inspect before running and prefer deny-by-default on mutating entrypoints.
- Controlled execution of skill operations goes only through `tools/execution/registry.yaml` and the `tools/execution/` layer (approval/ops/registry/evidence), never by ad-hoc script invocation or `skills/*/execution.yaml` (forbidden).
- The fleet Cursor workspace is `/home/alexendros/Work` (multi-product workshop); do not treat `machineroom/` or another loose checkout as the workspace root.
- Canonical afiladocs SaaS checkout: `/home/alexendros/Work/afiladocs` (`Soluciones-Alexendros/afiladocs`). The old `saas-afiladocs` remote (now redirected) and `web/afiladocs` already point at `Soluciones-Alexendros/afiladocs`: both checkouts are the same canonical repo.
