---
name: local-security
description: "Defensive Linux host security: posture, auth logs, CVEs, sysctl/SSH hardening, AppArmor/SELinux, auditd, fail2ban. Use when asked to audit or harden the host. Not for code vulnerabilities (→ web-owasp) or cleanup (→ local-maintenance)."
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
  version: "8.0.5"
---

# Local Security

## Overview

Defensive security for a Linux host: posture inventory, sysctl and SSH hardening,
AppArmor/SELinux, auditd, fail2ban, malware and rootkit scans, host CVEs and light log
forensics. Read-only by default; hardening is a plan the operator approves and applies
in stages with rollback.

## When to Use

- The operator asks for a host security audit, hardening, bastionado or a CIS pass.
- SSH, open ports, firewall, fail2ban, AppArmor or SELinux need review.
- Suspicious logins or an incident: review auth logs and build a timeline.
- A package advisory or CVE affects the host, not the product being built.

## Not for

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

## References

| When                                                     | Read                                                                                                                   |
| -------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Inventory the current defensive posture                  | [postura-defensiva.md](references/postura-defensiva.md)                                                                |
| Full hardening baseline (CIS L1-L3, R1/R2)               | [hardening-baseline.md](references/hardening-baseline.md)                                                              |
| Quick post-install or quarterly pass                     | [hardening-checklist.md](references/hardening-checklist.md)                                                            |
| AppArmor profiles that break things                      | [apparmor-playbook.md](references/apparmor-playbook.md)                                                                |
| Auth logs, timeline, evidence                            | [forense-logs.md](references/forense-logs.md) (cookbook), [forensics-guide.md](references/forensics-guide.md) (method) |
| Malware and rootkit scans, their traps                   | [escaneos.md](references/escaneos.md)                                                                                  |
| Host CVEs and package advisories                         | [cve-tracking.md](references/cve-tracking.md)                                                                          |
| Original read-only check list (MAC, sysctl, SSH, auditd) | [linux-security-source.md](references/linux-security-source.md)                                                        |

Everything here is read-only until the operator approves a hardening plan from
`harden_plan.py`; apply it in R1 then R2 with the rollback the baseline describes.
