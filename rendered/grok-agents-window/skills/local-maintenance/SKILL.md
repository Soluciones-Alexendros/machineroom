---
name: local-maintenance
description: "Linux host maintenance: hygiene, updates, package/cache/log cleanup, orphans, boot and resource tuning, health KPIs on Arch-family, Debian or RHEL. Use when auditing or servicing the local OS. Not for hardening or forensics (→ local-security)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob, Bash, Write
disable-model-invocation: true
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "local"
  execution: "local-maintenance"
  health: "integrated"
  keywords:
    - local-maintenance
    - local
    - maintenance
    - linux
    - health
    - cleanup
    - optimization
  language: "en"
  type: "atomic"
  version: "9.0.6"
---

# Local Maintenance

## Overview

Linux system maintenance for an agent: hygiene, updates, cleanup, boot and resource
optimization, with a 0-100 Health Score. Read-only by default; writing modes go through
a reversible snapshot and a deterministic risk gate. Reference platform: Arch/Omarchy;
Debian and RHEL through adapters. Starts with a short guided interaction to pick the
objective, mode and depth.

## When to Use

- When asked to audit a Linux system
- For routine review
- For cleaning packages/caches/logs
- For pacman/AUR orphans
- For boot or resource optimization
- For OS health-check
- Periodic maintenance of Arch/EndeavourOS/CachyOS/Debian/RHEL

## Not for

- Hardening/forensics (→ local-security)

## Graduated Modes

| Mode           | Description                                      |
| -------------- | ------------------------------------------------ |
| Health-check   | Fingerprint + quick audit (P0+P1) + Health Score |
| Complete audit | Full audit P0-P4 + Health Score + diff temporal  |
| Routine        | Scheduled routine maintenance                    |
| Optimization   | Resource and boot optimization                   |
| Cleanup        | Clean caches, logs and orphan packages           |

## Tools

- `scripts/check_deps.py` — dependency check.
- `scripts/probe_system.py` — system fingerprint (read-only, feeds the audit).
- `scripts/audit_quick.py` — read-only health-check (P0+P1).
- `scripts/audit_full.py` — complete audit (P0-P4) + health score.
- `scripts/snapshot_state.py` — reversible state snapshot.
- `scripts/risk_gate.py` — deterministic risk validation.
- `scripts/clean_routine.py` — cleanup routine.
- `scripts/report_render.py` — report rendering (HTML/Markdown/JSON).
- `scripts/session_logger.py` — session logging.
- `scripts/common.py` — shared helpers (checks, findings collector, scoring).

## Health Integration

The standalone health capability was merged here: measuring health is the
first phase of maintaining a system, and the audit output is the input the rest of the
pipeline acts on.

```
probe_system.py  →  audit_quick.py / audit_full.py  →  report_render.py  →  remediación
(fingerprint)       (hallazgos P0-P4, solo lectura)    (informe + score)    (routine/optimize/clean)
```

- **Health phase is read-only.** No script in the audit path modifies the system. Writing
  modes (`routine`, `optimize`, `clean`) require `snapshot_state.py` + `risk_gate.py`.
- **Health Score (0-100)** = weighted sum of 5 categories: security 35, updates 25,
  hygiene 20, resources 10, stability 10. Each category averages its findings
  (PASS 100, WARN 40, FAIL 0) weighted by severity (P0 x8, P1 x4, P2 x2, P3/P4 x1);
  SKIP/ERROR do not score, so a non-applicable check never penalizes.
- **`stability`** holds journal/boot error volume (LOG-06/LOG-08); it no longer drags
  `security`, which only covers exposure checks (NET-04). Pure hardening (SSH/KR/FS-05-08/
  AU/UA/CR/FW/SD) stays in `local-security`.
- Bands: 90-100 Excellent, 70-89 Good, 50-69 Fair, 0-49 Critical.

## References

Read on demand, not up front:

| When                                         | Read                                                                              |
| -------------------------------------------- | --------------------------------------------------------------------------------- |
| First contact: pick objective, mode, depth   | [guided-interaction.md](references/guided-interaction.md)                         |
| Before any writing mode                      | [safety-policy.md](references/safety-policy.md)                                   |
| Before remediating a finding                 | [pitfalls.md](references/pitfalls.md) (known false positives)                     |
| Meaning of a check ID (PKG-, FS-, LOG-, ...) | [audit-checklist.md](references/audit-checklist.md)                               |
| How the Health Score is computed             | [metrics-scoring.md](references/metrics-scoring.md)                               |
| Arch, Omarchy, EndeavourOS, CachyOS          | [arch-maintenance.md](references/arch-maintenance.md)                             |
| Debian, Ubuntu, RHEL, Fedora                 | [debian-rhel-adapters.md](references/debian-rhel-adapters.md)                     |
| Junk files, stale builds, disk space         | [cribado-source.md](references/cribado-source.md)                                 |
| Which hygiene controls this skill verifies   | [hardening-baseline.md](references/hardening-baseline.md) (rest → local-security) |
