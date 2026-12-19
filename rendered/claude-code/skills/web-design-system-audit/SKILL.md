---
name: web-design-system-audit
description: "Read-only audit of the design system and style implementation quality of a single GitHub repository (and optional deployed website). Produce evidence-backed findings, executive summary, recommended action mode and a handoff ready for later specification work. Use when auditing design systems, style consistency or UI implementation quality. Not for accessibility/SEO/legal compliance (→ web-compliance), performance (→ web-performance) or writing a full specification (→ plan-specification)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "web"
  keywords:
    - web-design-system-audit
    - web
    - design-system
    - tokens
    - components
    - style-audit
  language: "en"
  type: "audit"
  version: "1.0.1"
---

# Web Design System Audit

## Overview

Read-only audit of the design system and style implementation quality of a single GitHub repository (and of its website if a URL is provided). The final product is evidence-backed findings, an executive summary, a recommended action mode and a handoff ready for a later specification session.

This skill does not implement changes, does not generate production component code and does not open a specification.

## When to Use

- Operator requests a design-system audit, style audit, UI audit or design consistency review of a repository.
- Need evidence-backed findings and a handoff for subsequent specification work.

**When NOT to use:** Web compliance (WCAG/GDPR/SEO) (→ web-compliance); performance and Core Web Vitals (→ web-performance); writing or approving a full specification (→ plan-specification or → plan-spec-driven); visual direction that belongs to an external design skill.

## Input

- Required: `owner/repo` (no spaces, no GitHub URL, no branch).
- Optional: website or deploy URL.
- Optional: preferred framework (shadcn/ui, daisyui, material-ui, chakra-ui, mantine, tailwind-only, none).
- Exactly one repository. If several are mentioned, stop and ask to choose one.
- If `owner/repo` is missing, stop and request it. Do not infer the repository.

## Forbidden

- Modify the repository, open a PR, write component code, create commits or push.
- Implement the redesign or generate production-ready design-system files.
- Open or write a specification. The handoff is delivered exclusively for later use.
- Emit a finding without complete evidence.
- Audit without a commit SHA obtained by tool in this turn.
- Walk the entire tree. Read only the minimum paths needed to close analysis fields.

## Analysis layers (always in this order)

1. **tokens-and-foundations** — Existence and quality of design tokens (colors, typography, spacing, radii, shadows, z-index, motion). CSS variables / Tailwind theme / tokens JSON vs hard-coded values. Scale consistency. Theme (light/dark) and system preference support.
2. **component-inventory** — Existing UI components and reuse degree. Obvious missing components. Implemented variants and states. Style or markup duplication.
3. **implementation-quality** — Inline styles vs utility classes vs CSS modules vs CSS-in-JS. Styles defined inside JSX/TSX/HTML. Naming consistency. Separation of concerns. Correct use of the detected UI framework.
4. **consistency-and-alignment** — Visual coherence across pages/sections. Observable differences between repository code and deployed website (if URL provided). Alignment with any declared design system or style guide.
5. **accessibility-and-states** — Visible focus, apparent contrast of text and icons, touch target sizes. Consistent error, disabled and loading states. ARIA or roles when required by the component (only observable facts in the code read).

## Output

Evidence-backed findings (one layer each), executive summary, recommended action mode, and a handoff ready for later use with → plan-specification or → plan-spec-driven.

## References

- [examples.md](references/examples.md) — worked audit examples and handoff templates

This skill is read-only and terminates after delivering the findings and handoff.
