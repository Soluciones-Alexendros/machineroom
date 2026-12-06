---
name: project-definition-of-done
description: >-
  Inspect and probe a repository against Definition of Done criteria, produce a scored readiness report and prioritized next plans. Use when assessing project readiness, DoD status, gaps, or next steps to reach Done. Not for writing specifications (→ plan-specification) or running the autonomous pipeline (→ plan-agentic-loop).
license: MIT
metadata:
  author: Soluciones-Alexendros
  version: "1.0.0"
  domain: project
  type: audit
  language: en
  keywords:
    - project-definition-of-done
    - project
    - dod
    - readiness
    - quality-gates
    - tech-debt
compatibility: grok-build, codex, opencode
allowed-tools: Read, Grep, Glob
---

# Project Definition of Done

## Overview

Inspect a repository, run non-destructive probes, contrast findings against Definition of Done criteria, and produce the current readiness state plus prioritized next plans to reach Done.

## When to Use

- Operator asks for DoD status, readiness check, "are we done?", or next steps to complete the project.
- Assessing gaps before closing an increment or starting a new phase.
- Generating a scored report with evidence and actionable plans.

**When NOT to use:** Authoring a specification or task list (→ plan-specification); running a continuous autonomous build loop (→ plan-agentic-loop); generic architecture review (→ project-architecture); release closure (→ project-status).

## Workflow

1. **Confirm context** — Verify repository root (`pwd`, `git rev-parse --show-toplevel`). Continue with filesystem inspection if not a git repo.
2. **Discover project type** — Inventory versioned package roots (`package.json`, `pyproject.toml`, `Cargo.toml`, …), excluding `node_modules`, `target`, `.git`. Read README, AGENTS.md, CONTRIBUTING.md.
3. **Static inspection** — Check existence of README, LICENSE, CHANGELOG, CI, tests, lint configs, templates. Grep for TODO/FIXME/XXX/HACK (exclude vendor/node_modules/dist). Prefer `--mode static` first.
4. **Probe / test execution** — Only in `--mode probe`: run fast, non-destructive language-specific commands under a controlled executor (pinned local binaries, budget, timeout). Never use `npx --yes`. Record per-tool status.
5. **Technical debt metrics** — Prefer bundled scripts (`scripts/scan-tech-debt.py`, complexity/duplication, TDR estimate, dependency health). Emit a rating only from valid analyzer sources (`ok` / `zero`). Missing / `not_run` / `not_installed` → unrated, never Rating A.
6. **Contrast against criteria** — Load `references/dod-criteria.md`. Assign Met / Partial / Missing with concrete evidence. A required gate in `not_run` (or absent) **blocks** the readiness dictamen — do not report Ready.
7. **Produce the report** — Follow `references/output-template.md`. Score = Met / total evaluated. Status: Ready (≥80%, no P0, required gates executed), Near, In Progress, Early, or Blocked. Prioritize P0 then quick wins. Every recommendation must be actionable.

## Probe modes

| Mode             | Flag                      | Behavior                                                                                                                     |
| ---------------- | ------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Static           | `--mode static` (default) | Package-root inventory + tool presence. Analyzers are `not_run` or `not_installed`. No subprocess analyzers, no `npx --yes`. |
| Controlled probe | `--mode probe`            | Execute pinned local tools only, with `--budget` and `--timeout`. Still never `npx --yes`.                                   |

## Probe status vocabulary

Every tool record must include `status`, `command`, `scope`, and `coverage`:

| Status          | Meaning                                                     |
| --------------- | ----------------------------------------------------------- |
| `ok`            | Probe completed with findings or non-empty output           |
| `zero`          | Probe completed with documented empty / clean result        |
| `not_installed` | Tool binary absent from PATH                                |
| `failed`        | Execution error (including non-zero empty provider failure) |
| `stale`         | Local/degraded data without known freshness                 |
| `not_run`       | Intentionally not executed (static mode, budget exhausted)  |

Never promote `skip` / missing tool / `not_run` to PASS, Met, or Rating A.

## Readiness gates

Language-required gates (e.g. `ruff` for Python, `npm_audit` for Node, `cargo_clippy` for Rust) that are `not_run` or `not_installed` set `readiness.dictamen = blocked`. Coverage and blockers are listed explicitly in the scan JSON.

## Output Rules

Always produce the full structured report (table + prioritized next plans). Quote real evidence. Do not invent results. End with ordered next plans.

## Tools

- `scripts/scan-tech-debt.py` — multistack inventory + per-tool probe status (JSON); `--mode static|probe`
- `scripts/complexity-and-dup.sh` — complexity + duplication
- `scripts/estimate-tdr.py` — TDR only from valid sources; unrated when none
- `scripts/dep-health.sh` — dependency freshness and CVEs
- `scripts/tests/smoke_sh.sh` — smoke for the script set
- `scripts/tests/test_fase3_sondas.py` — Fase 3 acceptance fixtures

## References

- [dod-criteria.md](references/dod-criteria.md) — full criteria catalog
- [output-template.md](references/output-template.md) — exact report structure
- [tech-debt-metrics.md](references/tech-debt-metrics.md) — practical technical debt metrics
- [professional-standards.md](references/professional-standards.md) — SQALE, Sonar, DORA, CISQ, ISO 25010 benchmarks

After delivering the report, the assessment is complete.
