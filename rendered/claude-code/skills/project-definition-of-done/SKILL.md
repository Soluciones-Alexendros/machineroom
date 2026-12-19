---
name: project-definition-of-done
description: "Inspect and probe a repository against Definition of Done criteria, produce a scored readiness report and prioritized next plans. Use when assessing project readiness, DoD status, gaps, or next steps to reach Done. Not for writing specifications (→ plan-specification) or running the autonomous pipeline (→ plan-agentic-loop)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "project"
  keywords:
    - project-definition-of-done
    - project
    - dod
    - readiness
    - quality-gates
    - tech-debt
  language: "en"
  type: "audit"
  version: "1.0.1"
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
2. **Discover project type** — Detect package managers, languages, frameworks, monorepo markers. Read README, AGENTS.md, CONTRIBUTING.md.
3. **Static inspection** — Check existence of README, LICENSE, CHANGELOG, CI, tests, lint configs, templates. Grep for TODO/FIXME/XXX/HACK (exclude vendor/node_modules/dist).
4. **Probe / test execution** — Run fast, non-destructive language-specific commands (npm test/lint, pytest, cargo test/clippy, go test, make targets). Time-box. Record exit codes.
5. **Technical debt metrics** — Prefer bundled scripts (`scripts/scan-tech-debt.py`, complexity/duplication, TDR estimate, dependency health) when present. Record values, thresholds and ratings.
6. **Contrast against criteria** — Load `references/dod-criteria.md`. Assign Met / Partial / Missing with concrete evidence. Adapt to project type.
7. **Produce the report** — Follow `references/output-template.md`. Score = Met / total evaluated. Status: Ready (≥80% and no P0), Near, In Progress, Early. Prioritize P0 then quick wins. Every recommendation must be actionable.

## Output Rules

Always produce the full structured report (table + prioritized next plans). Quote real evidence. Do not invent results. End with ordered next plans.

## Tools

- `scripts/scan-tech-debt.py` — multi-language scan (JSON)
- `scripts/complexity-and-dup.sh` — complexity + duplication
- `scripts/estimate-tdr.py` — approximate TDR + rating
- `scripts/dep-health.sh` — dependency freshness and CVEs
- `scripts/tests/smoke_sh.sh` — smoke for the script set

## References

- [dod-criteria.md](references/dod-criteria.md) — full criteria catalog
- [output-template.md](references/output-template.md) — exact report structure
- [tech-debt-metrics.md](references/tech-debt-metrics.md) — practical technical debt metrics
- [professional-standards.md](references/professional-standards.md) — SQALE, Sonar, DORA, CISQ, ISO 25010 benchmarks

After delivering the report, the assessment is complete.
