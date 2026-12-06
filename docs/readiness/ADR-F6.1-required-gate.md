# ADR — F6.1 required readiness gate (machineroom)

- Status: Accepted
- Date: 2026-12-06
- Approver: operator GO («Lanzalo»)

## Context

Wave 3 shipped an informational `reusable-readiness.yml` outside `ci-gate`. Offline self-audit initially reported `valid=true` with blocking findings (>0). Wiping debt to force green would violate the roadmap rule «deuda inicial registrada, no blanqueada».

Wave B (#121) burned down blocking to zero (fixtures + formal `EXC-*` where applicable). Wave C GO authorizes strict blocking enforcement.

## Decision

1. Rename/promote the caller job to `readiness` and list it in `ci-gate` `needs` + `REQUIRED_JOBS`.
2. Set `continue-on-error: false`.
3. Fail the job on hard errors (exit ≥2: missing evidence, secrets, path escape, invalid).
4. Set `fail-on-blocking: true` so exit 1 (blocking findings) fails `ci-gate` after debt burn-down.
5. Allow PR path-filter skips via `ALLOWED_SKIPS` (same pattern as `diagrams`).
6. Scope: this repository only.

## Consequences

- PRs that touch readiness paths must successfully run the auditor; crashes, missing evidence, and blocking findings block merge.
- Rollback: set `fail-on-blocking: false` (or drop `readiness` from `REQUIRED_JOBS` / `needs`) before reverting the reusable workflow.
