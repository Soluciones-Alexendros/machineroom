---
name: local-security
description:
  "Defensive Linux host security: posture, forensic record management,
  CVEs, sysctl/SSH hardening, AppArmor/SELinux, auditd and fail2ban. Use when the
  operator requests system security audit, host hardening or auth log review. Not
  for application code vulnerabilities (→ web-owasp) nor disk cleanup (→ local-maintenance)."
license: MIT
metadata:
  author: Soluciones-Alexendros
  version: "8.1.0"
  domain: local
  type: atomic
  language: en
  keywords:
    - local-security
    - local
    - security
    - hardening
    - apparmor
    - forensics
    - cve
  execution: local-security
compatibility: grok-build, codex, opencode
allowed-tools: Read, Grep, Glob, Bash, Write
disable-model-invocation: true
---

# Local Security

## Overview

Defensive Linux host security: posture, light forensic record management, CVEs, sysctl/SSH
hardening, AppArmor/SELinux, auditd and fail2ban. Use when the operator requests system
security audit, host hardening or auth log review. Not for application code vulnerabilities
(→ web-owasp) nor disk cleanup (→ local-maintenance).

## When to Use

- System security audit
- Host hardening
- Auth log review

## Not for:

- Application code vulnerabilities (→ web-owasp)
- Disk cleanup (→ local-maintenance)

## Components

| Component        | Description                 |
| ---------------- | --------------------------- |
| Posture          | Security posture assessment |
| CVEs             | Vulnerability tracking      |
| sysctl           | System parameter hardening  |
| SSH              | SSH server hardening        |
| AppArmor/SELinux | Mandatory access control    |
| auditd           | Audit daemon configuration  |
| fail2ban         | Brute force protection      |

## Progressive reading

| If the task involves…                | Read                                                            |
| ------------------------------------ | --------------------------------------------------------------- |
| Defensive posture snapshot           | [postura-defensiva.md](references/postura-defensiva.md)         |
| Hardening checklist                  | [hardening-checklist.md](references/hardening-checklist.md)     |
| Hardening baseline detail            | [hardening-baseline.md](references/hardening-baseline.md)       |
| AppArmor lifecycle                   | [apparmor-playbook.md](references/apparmor-playbook.md)         |
| CVE / package vuln tracking          | [cve-tracking.md](references/cve-tracking.md)                   |
| Auth / system log forensics          | [forensics-guide.md](references/forensics-guide.md)             |
| Log collection notes                 | [forense-logs.md](references/forense-logs.md)                   |
| Malware / rootkit scan orchestration | [escaneos.md](references/escaneos.md)                           |
| Source / canon notes                 | [linux-security-source.md](references/linux-security-source.md) |

## Tools

- `scripts/postura_seguridad.sh` — defensive posture snapshot.
- `scripts/forense_collector.py` — log forensics collection.
- `scripts/vulns_check.py` — vulnerability check (apt/snap/Flatpak vocabulary).
- `scripts/harden_plan.py` — hardening plan.
- `scripts/scan_orchestrator.py` — malware/rootkit scan orchestration.
- `scripts/apparmor_lifecycle.py` — AppArmor profile lifecycle.

## Output

Evidence-backed host security report with coverage by source/distro and a
defensive plan that names effects for each proposed change.
