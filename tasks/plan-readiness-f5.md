# Plan: readiness F5.1 — reusable workflow (informational)

## Scope

Ship **F5.1 only**: informative `workflow_call` for offline readiness audit.

Out of scope: F5.2–F5.5 destructive waves / `repo-standard` migrate; F6.1 blocking `ci-gate`; DoD close.

## Deliverables

1. `.github/workflows/reusable-readiness.yml`
   - `workflow_call` inputs: `repo-path`, `offline` (default true), `continue-on-error` (default true)
   - Checkout pin SHA (same style as `reusable-python.yml`)
   - `permissions: contents: read` on the job
   - `PYTHONPATH=tools uv run python -m readiness.cli audit --offline --out $RUNNER_TEMP/readiness-out` + `readiness`
   - Upload artifact; missing evidence → warning, not fail
2. Caller opt-in in `.github/workflows/ci.yml`
   - Job `readiness-informational` with path filter on `tools/readiness/**`, `config/readiness/**`, `docs/readiness/**`, `reusable-readiness.yml`
   - **Outside** `needs` / `REQUIRED_JOBS` of `ci-gate`
3. `docs/readiness/fleet/WAVES.md` — mark workflow present; F5.2–F5.4 stay documented / evidence_request

## Acceptance

- [x] Informative job never listed in `REQUIRED_JOBS`
- [x] `--out` / artifacts under `$RUNNER_TEMP` (outside checkout)
- [x] `continue-on-error: true` by default
- [ ] Human GO required before flipping to required (see F6.1 checklist)

## Branch

`plan/readiness-f5-workflow`
