# Runbook — exceptions (F6.4)

## When to open an exception

- Blocking finding is a known false positive with owner + expiry
- Evidence cannot be collected (e.g. web-only product → `evidence_request`)
- Temporary waiver while a fix lands (max TTL documented)

## Rules

1. Exceptions are **not** PASS. Record `blocked` / `not_applicable` / `GO_WITH_EXCEPTION` with reason.
2. Every exception needs: owner, rationale, expiry (`YYYY-MM-DD`), linked issue/PR.
3. Expired exceptions reopen as findings; do not auto-renew.
4. Never waive secret-leak or path-escape failures.

## Template

```markdown
### Exception ID: EXC-YYYYMMDD-NN

- Product / criterion:
- Verdict substituted: blocked | not_applicable | GO_WITH_EXCEPTION
- Owner:
- Expires:
- Evidence / links:
- Removal condition:
```

## Update path

Store durable exceptions in the product's readiness docs or fleet pack; keep the engine catalogs free of silent suppressions.
