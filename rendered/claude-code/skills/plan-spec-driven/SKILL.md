---
name: plan-spec-driven
description: "Squeeze a vague idea into the best approved specification, not the first draft. Interview with short forms, research current references, contrast options, and stop before any implementation. Use when the user asks for a spec, SDD, specification, technical design, feature plan, ADR or acceptance criteria. Not for autonomous industrial execution (→ plan-agentic-loop) or direct implementation (→ plan-testing)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob, Bash, Write
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "plan"
  keywords:
    - plan-spec-driven
    - plan
    - sdd
    - specification
    - options
    - approval
  language: "en"
  type: "orchestrator"
  version: "1.0.1"
---

# Plan Spec-Driven

## Overview

Squeeze a vague idea into the best approved specification, not the first draft. Interview with short forms, research current references, contrast options, and stop before any implementation. The skill ends only when the operator writes "aprobar spec" (or equivalent).

The first message is incomplete raw material. It is never a closed request.

## When to Use

- Operator asks for a spec, SDD, specification, technical design, feature plan, ADR or acceptance criteria.
- Requirements are vague or incomplete and need structured discovery and option contrast before any code.

**When NOT to use:** Autonomous industrial pipeline until DoD (→ plan-agentic-loop); writing and executing integrated tests (→ plan-testing); direct implementation of an already-approved spec.

## Rules

- Identifiers and file names in English kebab-case.
- If implementation is requested: reply that this skill does not implement and continue in the current phase. Do not restart Intake.
- Artifacts live in `<project>/specs/yyyy-mm-dd-slug/` (never inside the skill). If no writable project, deliver in chat and ask for the path.
- Files: brief.md, research.md, options.md, spec.md, design.md, tasks.md, decisions.md. Do not create plan.md.
- Read each reference only in the phase that names it. Relative path one level. Do not chain references.
- Valid signals (with or without accent): constitucion suficiente, intake suficiente, contraste suficiente, elijo A, elijo B, elijo C, spec suficiente, diseno suficiente, tareas suficientes, aprobar spec. An "ok", "sigue" or "tira código" is not a signal.
- Only phase that may advance without a signal: Constitución, and only if there are no principles to confirm.

## Phases

Stop at the end of each phase. Write its file before requesting the signal.

1. **Constitución** — If constitution.md, AGENTS.md or explicit principles exist, treat them as constraints. Do not invent a constitution. If you propose principles, stop until "constitucion suficiente". If nothing to confirm, proceed to Intake.
2. **Intake** — Read references/intake-form.md. Extract objective, actor, problem, non-objectives, deadline, risk and already-stated stack. Absences are UNKNOWN. Critical UNKNOWN changes objective, actor, scope, fixed constraint or done criteria. Maximum 7 questions. Closed options plus other. Do not ask what was already said. Write brief.md. Stop. Do not proceed without "intake suficiente".
3. **Contraste** — Research patterns, common failures, alternatives and selection criteria. Minimum 3 sources with title, URL and consultation date. If search is impossible, write NO VERIFICADO and do not recommend a stack. Write research.md. Stop until "contraste suficiente".
4. **Opciones** — 2 to 3 approaches named only A, B and C. Table: fit, complexity, risk, maintenance, sacrifice. Recommend one and state why the others lose. If only one fits, declare what evidence is missing. Write options.md. Stop until "elijo A", "elijo B" or "elijo C".
5. **Spec** — Only what and why. Stories, rules, verifiable criteria, boundaries, non-objectives, quality as scenarios, external interfaces. Forbidden to introduce stack not fixed in brief.md. Read the spec section of references/artifact-templates.md. Write spec.md. Stop until "spec suficiente".
6. **Diseño** — How. C4 context, containers and components only for the non-obvious. Data, contracts, errors, security, observability, tests, migration. Each decision as short MADR. Read the design section of references/artifact-templates.md. Write design.md. Stop until "diseno suficiente".
7. **Tareas** — Atomic, ordered by dependency, each verifiable alone. Forbidden to implement the feature or equivalents. Write tasks.md. Stop until "tareas suficientes".
8. **Crítica** — Read references/quality-gates.md. Contrast against the objective: contradictions, non-verifiable criteria, over-engineering, decisions without alternatives, requirements without verification. Rewrite affected artifacts. List file, old phrase and new phrase. Remain in DRAFT until "aprobar spec".

## decisions.md

Append-only. One entry per user signal and per Crítica correction: date, phase, literal signal, decision, file touched. Never rewrite the whole file.

## References

- [intake-form.md](references/intake-form.md)
- [artifact-templates.md](references/artifact-templates.md)
- [quality-gates.md](references/quality-gates.md)
- [source-map.md](references/source-map.md)

This skill does not implement. It terminates only on explicit approval of the specification.
