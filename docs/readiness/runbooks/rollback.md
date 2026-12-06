# Runbook — rollback (F6.4)

## Scope

Revert readiness integration without destroying historical evidence packs under `docs/readiness/`.

## Workflow caller

1. Remove or `if: false` the `readiness-informational` job in `.github/workflows/ci.yml`.
2. Or pin caller to a prior commit SHA that predates the reusable workflow.
3. Confirm `REQUIRED_JOBS` in `ci-gate` never listed readiness (F5.1 contract).

## Release gate dry-run

- `verify-release --dry-run` is non-mutating; rollback = stop invoking it in release scripts.
- Do not delete local evidence directories used for audits unless operators confirm.

## Fleet / pilot docs

- Pilot JSON under `docs/readiness/pilots/` is historical; prefer amend-forward over delete.
- Destructive `repo-standard` migration remains out of scope until explicit GO (F5.5).

## Verification after rollback

```bash
# ci-gate must not require readiness
grep -n 'REQUIRED_JOBS' .github/workflows/ci.yml
```
