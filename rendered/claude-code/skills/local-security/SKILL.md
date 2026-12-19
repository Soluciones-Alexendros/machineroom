---
name: local-security
description: "Defensive Linux host security: posture, forensic record management, CVEs, sysctl/SSH hardening, AppArmor/SELinux, auditd and fail2ban. Use when the operator requests system security audit, host hardening or auth log review. Not for application code vulnerabilities (→ web-owasp) nor disk cleanup (→ local-maintenance)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob, Bash, Write
disable-model-invocation: true
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "local"
  execution: "local-security"
  keywords:
    - local-security
    - local
    - security
    - hardening
    - apparmor
    - forensics
    - cve
  language: "en"
  type: "atomic"
  version: "8.0.2"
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

## Tools

- `scripts/postura_seguridad.sh` — defensive posture snapshot.
- `scripts/forense_collector.py` — log forensics collection.
- `scripts/vulns_check.py` — vulnerability check.
- `scripts/harden_plan.py` — hardening plan.
- `scripts/scan_orchestrator.py` — malware/rootkit scan orchestration.
- `scripts/apparmor_lifecycle.py` — AppArmor profile lifecycle.
