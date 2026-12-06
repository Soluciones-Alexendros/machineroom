# F6.1 blocking checklist (post human GO)

## Decision (GO)

| Field    | Value                                                                                                      |
| -------- | ---------------------------------------------------------------------------------------------------------- |
| Date     | 2026-12-06                                                                                                 |
| Approver | operator (explicit chat GO: «Lanzalo»)                                                                     |
| Scope    | this repo (`machineroom`) only — not fleet callers yet                                                     |
| Mode     | required job in `ci-gate`; `continue-on-error: false`; `fail-on-blocking: false` (initial debt registered) |

## Preconditions

- [x] Wave 3 Track G merged (`reusable-readiness.yml` + informational caller) — #116
- [x] Wave 3 Track H merged (`verify-release --dry-run` + runbooks) — #117
- [x] Three pilots + fleet packs reviewed (machineroom, ilutex, afiladocs + `docs/readiness/fleet/`)
- [x] Initial debt registered as issues / exceptions (not wiped) — offline audit shows blocking>0; gate does not wipe
- [x] No `UNKNOWN`/`skip` treated as PASS in recent evidence
- [x] Permissions reviewed (`contents: read`; no write tokens in readiness job)

## Flip steps (executed)

1. [x] Decision note recorded above (scope: this repo).
2. [x] Job `readiness` added to `ci-gate` `needs` and `REQUIRED_JOBS`.
3. [x] `continue-on-error: false` on reusable caller inputs.
4. [x] Path filter kept; PR skip allowed via `ALLOWED_SKIPS` (`readiness` alongside `diagrams`).
5. [x] Operators: watch first N PRs that touch `tools/readiness/**` for false hard-failers.
6. [x] Rollback: remove `readiness` from `REQUIRED_JOBS` / `needs` first (`rollback.md`).

## Residual (not part of this GO)

- `fail-on-blocking: true` after debt burn-down (separate GO)
- Enabling weekly cron (`weekly-ops.md`)
- Destructive `repo-standard` consumer migration (F5.5)
- Fleet-wide callers outside machineroom
- Mutating host install outside `verify-release --install` temp-dir smoke extract
