---
name: web-owasp
description: "OWASP code security review: injection, XSS, authn/authz, crypto, SSRF, secrets and misconfiguration. Use when reviewing code for vulnerabilities. Not for dependency CVEs (→ role-linux) or web compliance (→ web-compliance)."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "web"
  keywords:
    - web-owasp
    - web
    - owasp
    - injection
    - xss
    - authz
    - crypto
  language: "en"
  type: "audit"
  version: "8.1.0"
---

# Web OWASP

## Overview

Source-code security review mapped to the **OWASP Top 10:2025**. The output is a list of
findings with file and line, the 2025 category, severity, evidence and a fix. It is a
checklist-driven review, not a certification or a penetration test.

## When to Use

- A change touches untrusted input, authentication, sessions, authorization, crypto,
  file handling, outbound requests, deserialization or error handling.
- The operator asks for a security review, an OWASP pass or "is this code safe?".
- Before closing a task that adds an endpoint, a form, a webhook or a new integration.

Not for: dependency CVEs, SBOM or supply-chain provenance (→ role-linux), OS and SSH
hardening (→ local-security), legal or accessibility compliance (→ web-compliance),
release closure (→ project-status).

## Procedure

1. **Scope.** List the entry points in the diff or module: routes, handlers, CLI args,
   queue consumers, file uploads, templates. Name the trust boundary each one crosses.
2. **Fast scan.** Grep for the patterns in [quick-patterns.md](references/quick-patterns.md)
   (`eval`, `pickle.loads`, `innerHTML`, string-built SQL, `shell=True`, hardcoded secrets).
   Every hit is a candidate, not yet a finding.
3. **Category pass.** Walk the table below. For each category that applies, open its
   reference and check the code against it. Skip categories with no surface and say so.
4. **Confirm.** A finding needs a concrete path from untrusted input to the sink, or a
   missing control on a sensitive operation. Pattern matches without a path are `info`.
5. **Report** in the output format below. Do not mix OWASP editions in one report.

## OWASP Top 10:2025 map

| ID  | Category                              | What to look for                                                      | Reference                                                                                                              |
| --- | ------------------------------------- | --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| A01 | Broken Access Control (incl. SSRF)    | Server-side authz on every object, IDOR, CORS, outbound URL allowlist | [authorization.md](references/authorization.md), [ssrf.md](references/ssrf.md), [csrf.md](references/csrf.md)          |
| A02 | Security Misconfiguration             | Debug on, default creds, verbose errors, missing headers, open CORS   | [misconfiguration.md](references/misconfiguration.md), [infrastructure-docker.md](references/infrastructure-docker.md) |
| A03 | Software Supply Chain Failures        | Lockfiles, unpinned actions, install scripts, provenance              | → role-linux ([supply-chain.md](references/supply-chain.md))                                                           |
| A04 | Cryptographic Failures                | Weak algorithms, custom crypto, keys in code, missing TLS             | [cryptography.md](references/cryptography.md), [data-protection.md](references/data-protection.md)                     |
| A05 | Injection (SQL, OS, XSS, template)    | Parameterized queries, context-aware output encoding, no `eval`       | [injection.md](references/injection.md), [xss.md](references/xss.md)                                                   |
| A06 | Insecure Design                       | Missing limits, abuse cases, trust boundaries, business rules         | [business-logic.md](references/business-logic.md), [api-security.md](references/api-security.md)                       |
| A07 | Authentication Failures               | Password hashing, MFA, session fixation, JWT validation, lockout      | [authentication.md](references/authentication.md)                                                                      |
| A08 | Software or Data Integrity Failures   | Unsafe deserialization, unsigned updates, untrusted CI artifacts      | [deserialization.md](references/deserialization.md), [file-security.md](references/file-security.md)                   |
| A09 | Security Logging & Alerting           | Security events logged and alerted, no secrets or PII in logs         | [logging.md](references/logging.md)                                                                                    |
| A10 | Mishandling of Exceptional Conditions | Fail-open paths, swallowed errors, leaked stack traces, partial state | [error-handling.md](references/error-handling.md)                                                                      |

Language patterns: [languages-javascript.md](references/languages-javascript.md),
[languages-python.md](references/languages-python.md). LLM and agent threats (prompt
injection, tool abuse) are a separate OWASP list: [modern-threats.md](references/modern-threats.md),
only when that scope is explicit. Secure-by-default habits for new code:
[hardening-source.md](references/hardening-source.md). One-page checklist:
[security-checklist.md](references/security-checklist.md).

## Output format

```markdown
| # | Severity | OWASP 2025 | File:line | Finding | Evidence | Fix |
```

Severity is `critical`, `high`, `medium`, `low` or `info`. End with the categories
reviewed, the ones skipped as `not_applicable` and why, and anything left `not_run`
(for example, no runtime to test a header). Never report PASS for a category you did
not check.
