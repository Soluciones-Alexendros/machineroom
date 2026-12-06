# ADR — F6.1 required readiness gate (machineroom)

- Status: Accepted
- Date: 2026-12-06
- Approver: operator GO («Lanzalo»)

## Context

Wave 3 shipped an informational `reusable-readiness.yml` outside `ci-gate`. Offline self-audit currently reports `valid=true` with blocking findings (>0). Wiping debt to force green would violate the roadmap rule «deuda inicial registrada, no blanqueada».

## Decision

1. Rename/promote the caller job to `readiness` and list it in `ci-gate` `needs` + `REQUIRED_JOBS`.
2. Set `continue-on-error: false`.
3. Fail the job on hard errors only (exit ≥2: missing evidence, secrets, path escape, invalid).
4. Keep `fail-on-blocking: false` so exit 1 (blocking findings) warns and uploads artifacts without failing `ci-gate`.
5. Allow PR path-filter skips via `ALLOWED_SKIPS` (same pattern as `diagrams`).
6. Scope: this repository only.

## Consequences

- PRs that touch readiness paths must successfully run the auditor; crashes/missing evidence block merge.
- Pre-existing blocking scores remain visible in artifacts and do not block merge until a later GO flips `fail-on-blocking`.
- Rollback: drop `readiness` from `REQUIRED_JOBS` / `needs` before reverting the reusable workflow.
