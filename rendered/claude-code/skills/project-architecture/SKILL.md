---
name: project-architecture
description: "Code architecture analysis: structure, dependencies, drift and refactoring opportunities. Use when reviewing how code is organized. Not for security review (→ web-owasp) or CVE audits (→ role-linux)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "project"
  keywords:
    - project-architecture
    - project
    - architecture
    - dependency-mapping
    - drift
    - metrics
  language: "en"
  type: "audit"
  version: "8.1.0"
---

# Project Architecture

## Overview

Read-only analysis of how a codebase is organized: module boundaries, dependency
direction, cycles, coupling, size and complexity hot spots, and drift from the intended
design (ADRs, layer rules). The output is a short map plus ranked refactoring
opportunities, each tied to evidence.

## When to Use

- Before a large change, to know which modules it crosses and what depends on them.
- The operator asks to "review the architecture", map modules, find circular
  dependencies or coupling, or assess code health.
- A plan or ADR claims a structure and you need to check the code still matches it.

Not for: security review (→ web-owasp), dependency CVEs or SBOM (→ role-linux),
small changes inside one module (use the matching `role-*` skill), repository
lifecycle or release (→ project-status).

## Procedure

1. **Intended design.** Read `ARCHITECTURE.md`, ADRs and any layer rules in the repo.
   Write down the expected boundaries in one or two lines each.
2. **Actual graph.** Generate the module graph and the cycle list with the tool for the
   stack ([dependency-mapping.md](references/dependency-mapping.md)).
3. **Hot spots.** Measure size and complexity per module and cross them with git churn
   (`git log --format= --name-only | sort | uniq -c | sort -rn | head`): large, complex
   and often-changed files come first ([metrics-guide.md](references/metrics-guide.md)).
4. **Drift.** Compare the graph with the intended design: imports against layer
   direction, new cycles, public API changes ([drift-detection.md](references/drift-detection.md)).
5. **Report.** Rank findings by impact on the next change, not by tool score.

## Tools by stack

| Stack                 | Graph and cycles                           | Size and complexity                   |
| --------------------- | ------------------------------------------ | ------------------------------------- |
| JavaScript/TypeScript | `madge --circular`, `dependency-cruiser`   | `scc`, `eslint complexity`            |
| Python                | `pydeps --show-cycles`, `import-linter`    | `radon cc`, `radon mi`                |
| Rust                  | `cargo tree`, `cargo modules dependencies` | `scc`, `clippy::cognitive_complexity` |
| Go                    | `go mod graph`, `go list -deps`            | `gocyclo`, `scc`                      |

When a tool is not installed, say which one and fall back to `grep`-based import maps;
mark the metric `not_run` rather than estimating it.

## Output format

1. Module map: one line per top-level module with its responsibility and inbound and
   outbound dependencies.
2. Findings table: `| # | Kind (cycle, layer-violation, hot-spot, drift) | Location | Evidence | Suggested change | Effort |`.
3. Top three refactors that would make the next planned change easier.
