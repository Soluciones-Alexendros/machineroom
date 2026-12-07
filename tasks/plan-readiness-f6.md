# Plan: readiness F6.2–F6.4 — release gate dry-run + runbooks

## Scope

- CLI `verify-release --dry-run` + `tools/readiness/release_gate.py`
- Runbooks under `docs/readiness/runbooks/`
- Roadmap ticks for F5.1 (workflow present via Track G) and F6.2–F6.4 **documented**

Out of scope: F6.1 blocking `ci-gate`, F6.5 human DoD close, enabling weekly cron.

## Deliverables

1. `release_gate.py` — artifact digest, optional CycloneDX/SPDX SBOM, DoD scores from `readiness.json`, evidence TTL
2. CLI `verify-release --dry-run` (+ `--json`)
3. Tests: wrong digest, expired evidence, dry-run OK; blocked ≠ PASS
4. Runbooks: `auditor-failure.md`, `rollback.md`, `exceptions.md`, `weekly-ops.md` (cron draft **disabled** + issue limits)
5. `f6-blocking-checklist.md` for post-GO flip
6. `04-roadmap.md` ticks F5.1 / F6.2–F6.4 only

## Acceptance

- [x] Wrong artifact / expired evidence → FAIL
- [x] Missing expected digest → blocked (not PASS)
- [x] Cron documented disabled
- [ ] Human GO before F6.1 / DoD checkbox

## Branch

`plan/readiness-f6-ops`

## Stop humano

After G+H merge: request GO for (1) three pilots + fleet, (2) readiness in `ci-gate` required, (3) mark DoD in `04-roadmap.md`.
