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

1. Add a row in the product pilot (`docs/readiness/pilots/<product>/exceptions.md`) using the template above.
2. Mirror the criterion in [`docs/readiness/exceptions.yaml`](../exceptions.yaml) (`N/A` + `na_rule` + `na_justification` + `expires`).
3. Keep the engine catalogs free of silent suppressions — the evaluator loads `exceptions.yaml` at audit time; expired rows reopen as findings.
