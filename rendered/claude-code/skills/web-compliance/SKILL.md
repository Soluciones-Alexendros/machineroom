---
name: web-compliance
description: "Web compliance audit: accessibility (WCAG 2.2 AA / EN 301 549), legal (GDPR, Consent Mode v2, privacy policy, cookies), SEO on-page/off-page/SEM/analytics. PASS/FAIL/N/A matrix, weighted scoring, web compliance verdict POSITIVE/NEGATIVE/PARTIAL and remediation plan RICE. Use when auditing web compliance, dictating web compliance or remediation plan for SEO/accessibility/legal. Not for performance audits (→ web-performance) nor dependency scanning (→ role-linux)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "web"
  keywords:
    - web-compliance
    - web
    - compliance
    - wcag
    - gdpr
    - seo
    - remediation
  language: "en"
  type: "audit"
  version: "8.1.1"
---

# Web Compliance

## Overview

Web compliance audit: accessibility (WCAG 2.2 AA / EN 301 549), legal (GDPR, Consent Mode v2,
privacy policy, cookies), SEO on-page/off-page/SEM/analytics. PASS/FAIL/N/A matrix, weighted
scoring, dictamen and remediation plan RICE. Use when auditing web compliance, dictating web
compliance or remediation plan for SEO/accessibility/legal.

## When to Use

- When web compliance audit is requested
- For web compliance verdict
- For SEO/accessibility/legal remediation plan

## Not for:

- Performance audits (→ web-performance)
- Dependency scanning (→ role-linux)
- Security overlap (→ web-owasp)
- Core Web Vitals (→ web-performance)
- Application security review (→ web-owasp)
- Certifying full GDPR or accessibility compliance from an automated scan alone

## Departments (pillars)

| Pillar                    | Scope                                             | Obligation                                                                |
| ------------------------- | ------------------------------------------------- | ------------------------------------------------------------------------- |
| **ACC**                   | Accessibility (WCAG 2.2 AA / EN 301 549)          | Mandatory for dictamen POSITIVO                                           |
| **TEC**                   | Technical SEO / on-page machine-readable surfaces | Mandatory for dictamen POSITIVO                                           |
| **LEG**                   | Legal / privacy / cookies / Consent Mode v2       | Mandatory for dictamen POSITIVO                                           |
| **VIS** / analytics / SEM | Visibility and measurement                        | Commercial / engagement — scored when in scope, not a POSITIVO gate alone |

Separate **commercial** criteria (reach, SEM spend signals, marketing analytics) from the
**mandatory** pillars of the engagement (ACC/TEC/LEG). Optional pillars may appear in
`pilares_evaluados` without unlocking POSITIVO by themselves.

## Three distinct figures

1. **cobertura_pct** — fraction of applicable controls with a definitive result (N/A out).
2. **pct_global** — weighted mean using pillar weights only among pillars **with data**.
3. **dictamen** — `POSITIVO` / `PARCIAL` / `NEGATIVO` / `SIN DATOS`.

The dictamen **names the pillars actually evaluated** (`pilares_evaluados`) and the
mandatory set (`pilares_obligatorios`). Sticky adverse evidence (FAIL/WARN) inside one
evaluation id is not cleared by a later PENDING/PASS; remediation is a new evaluation.

## Progressive reading

| If the task involves…      | Read                                                |
| -------------------------- | --------------------------------------------------- |
| WCAG 2.2 criteria          | [wcag22.md](references/wcag22.md)                   |
| Accessibility source notes | [a11y-source.md](references/a11y-source.md)         |
| SEO sources / on-page      | [seo-source.md](references/seo-source.md)           |
| SEM / paid visibility      | [sem.md](references/sem.md)                         |
| Check matrix               | [checklist.md](references/checklist.md)             |
| Playbook / procedure       | [playbook.md](references/playbook.md)               |
| RICE remediation           | [remediation.md](references/remediation.md)         |
| Glossary                   | [glossary.md](references/glossary.md)               |
| Troubleshooting scripts    | [troubleshooting.md](references/troubleshooting.md) |
| Worked case                | [caso-alexendros.md](references/caso-alexendros.md) |

## Tools

- `scripts/audit_page.py` — audit a page against the checks.
- `scripts/contrast.py` — WCAG contrast verification.
- `scripts/score.py` — weighted scoring + dictamen.
- `scripts/report.py` — report rendering (names evaluated pillars).
- `scripts/selftest.py` — toolchain self-test.

## Output

Three traceable figures plus a conclusion scoped to evaluated pillars. Empty input →
`SIN DATOS`. A single PASS over the catalog is incomplete, not POSITIVO.
