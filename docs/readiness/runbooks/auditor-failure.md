# Runbook — auditor failure (F6.4)

## Symptoms

- `readiness.cli audit` / `readiness` exits non-zero
- Informational workflow uploads empty/partial artifact
- `readiness.json` missing or `valid=false`
- UNKNOWN / skip findings appear where PASS was expected

## Immediate actions

1. Confirm `--offline` and `--out` outside the checkout (`$RUNNER_TEMP` in CI).
2. Re-run locally:

```bash
out="$(mktemp -d)"
PYTHONPATH=tools uv run --project tools python -m readiness.cli audit \
  --repo . --offline --out "$out" --commit "$(git rev-parse HEAD)"
PYTHONPATH=tools uv run --project tools python -m readiness.cli readiness \
  --repo . --evidence "$out" --json
```

3. Inspect `evidence.json` / `readiness.json` for adapter errors; never treat `skip` / `UNKNOWN` / missing evidence as PASS.
4. If a secret (`ghp_`) appears in blobs: treat as incident — scrub artifact, rotate token, do not re-upload.

## Escalation

- Adapter bug → fix under `tools/readiness/` with regression test; keep informative CI until green.
- Catalog / rule false positive → open exception via `exceptions.md`; do not silence by flipping PASS.

## Rollback

Disable caller job `readiness-informational` or set `continue-on-error: true` (default). Do **not** add readiness to `ci-gate` `REQUIRED_JOBS` without human GO (see `f6-blocking-checklist.md`).
