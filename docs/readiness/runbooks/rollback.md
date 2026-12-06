# Runbook — rollback (F6.4)

## Scope

Revert readiness integration without destroying historical evidence packs under `docs/readiness/`.

## Workflow caller

1. Remove `readiness` from `ci-gate` `needs` and `REQUIRED_JOBS` first (F6.1 rollback).
2. Optionally set caller `if: false` or restore `continue-on-error: true`.
3. Or pin caller to a prior commit SHA that predates the required flip.

## Release gate

- `verify-release` (default dry-run) is non-mutating; rollback = stop invoking it in release scripts.
- `verify-release --install` only extracts archives into a temp directory for smoke checks; rollback = stop using `--install` in release automation.
- Do not delete local evidence directories used for audits unless operators confirm.

## Fleet / pilot docs

- Pilot JSON under `docs/readiness/pilots/` is historical; prefer amend-forward over delete.
- Destructive `repo-standard` migration remains out of scope until explicit GO (F5.5).

## Verification after rollback

```bash
# ci-gate must not require readiness
grep -n 'REQUIRED_JOBS' .github/workflows/ci.yml
```
