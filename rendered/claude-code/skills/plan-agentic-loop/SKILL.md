---
name: plan-agentic-loop
description: "Run an industrial autonomous pipeline on a local repository: take context, auto-generate a professional roadmap and specifications, then execute a ReAct loop until external Definition of Done checks pass or a hard limit is reached. Use when the user wants continuous autonomous analyze / specify / build / debug cycles on a repo until DoD. Not for human-gated specification only (→ plan-specification) or one-shot readiness audits (→ project-definition-of-done)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob, Bash, Write
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "plan"
  keywords:
    - plan-agentic-loop
    - plan
    - autonomous
    - react-loop
    - dod
    - industrial-pipeline
  language: "en"
  type: "orchestrator"
  version: "1.0.1"
---

# Plan Agentic Loop

## Overview

Execute an industrial autonomous pipeline on a local repository: context intake → automatic professional roadmap + specifications → ReAct loop until external Definition of Done checks pass or a hard limit is reached. The model proposes; the runtime verifies externally and controls stop. Closure and publication hand off to → project-status.

## When to Use

- Operator wants to put a repository into an autonomous industrial loop until DoD.
- After initial context, automatically generate specifications and a professional roadmap.
- Continuous analyze / specify / build / debug cycle until DoD is requested.

**When NOT to use:** Human-gated specification and approval only (→ plan-specification); one-shot readiness audit (→ project-definition-of-done); release closure of a single increment (→ project-status).

## Pipeline (autonomous after initial context)

1. **Context Intake** — Observe pwd, git state, project type, README, AGENTS.md, existing dod.md. Capture objective and constraints. Write durable summary to `.agent-loop/context.md`. Ask at most once for critical UNKNOWN gaps (max 3 questions), then continue autonomously. Initialize scorecard. Generate or strengthen `dod.md` if missing/weak.
2. **Auto Plan-Roadmap + Spec Drafting** — Generate roadmap using SDD + DoD criteria + professional standards (SQALE/Sonar/DORA/ISO 25010). Auto-write artifacts under `.agent-loop/specs/` (brief.md, roadmap.md, spec.md, design.md, tasks.md). Contrast against DoD. Append-only `decisions.md`. No intermediate human signals (industrial mode).
3. **ReAct Loop** — Analyze → plan next atomic change → implement → external verification → continue or stop. Use quality gates (coverage, complexity, duplication, TDR, CVEs, linters). Prefer scripts from `project-definition-of-done` when available.
4. **Professionalization rules** — Small functions, clear names, no dead code or critical TODOs, public surface documentation, short ADRs, light TDD, remove duplication and excess complexity before closing an iteration.
5. **Hard limits** — max_iterations (default 20), budget, stagnation (same failure or empty diff N times). Stop without handoff on limit.
6. **Anti-reward-hacking** — Protect tests, assertions, dod.md, scorecard and criteria files. Any weakening is rejected and treated as failure.

## Stop reasons

- `dod-passed` (success; hand off to → project-status for commit, PR and merge)
- `max-iterations` / `budget` / `stagnation` (stop, no handoff)
- `error-irrecuperable` (stop, no handoff)

## Audit and durable context

- Receipt per iteration in `.agent-loop/receipts/`.
- Live scorecard in `.agent-loop/dod-scorecard.md`.
- Spec and roadmap artifacts remain as reusable context.

## Boundaries

- No pure remote operation without local shell.
- No privilege expansion outside the repository workspace.
- No human approval per cycle after intake (industrial mode).

## References

- [industrial-pipeline.md](references/industrial-pipeline.md) — pipeline detail, scorecard, quality gates and templates
- [verification.md](references/verification.md) — external verification algorithm
- [dod-format.md](references/dod-format.md) — expected dod.md format

After generating the specs, enter the ReAct loop directly. Do not request intermediate confirmation.
