# F6.1 blocking checklist (post human GO)

## Decision (GO) — required gate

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

## Flip steps (executed) — F6.1 required

1. [x] Decision note recorded above (scope: this repo).
2. [x] Job `readiness` added to `ci-gate` `needs` and `REQUIRED_JOBS`.
3. [x] `continue-on-error: false` on reusable caller inputs.
4. [x] Path filter kept; PR skip allowed via `ALLOWED_SKIPS` (`readiness` alongside `diagrams`).
5. [x] Operators: watch first N PRs that touch `tools/readiness/**` for false hard-failers.
6. [x] Rollback: remove `readiness` from `REQUIRED_JOBS` / `needs` first (`rollback.md`).

## Decision (GO) — fail on blocking (Wave C)

| Field    | Value                                                                                 |
| -------- | ------------------------------------------------------------------------------------- |
| Date     | 2026-12-06                                                                            |
| Approver | operator Build GO (Wave C flip; post #121 debt burn-down)                             |
| Scope    | this repo (`machineroom`) caller in `ci.yml` only                                     |
| Mode     | required job in `ci-gate`; `continue-on-error: false`; **`fail-on-blocking: true`** |

## Flip steps (executed) — blocking enforcement

1. [x] Wave B merged or stacked: offline self-audit `blocking_failures=0` with registered fixtures/exceptions (#121).
2. [x] `ci.yml` readiness caller: `fail-on-blocking: true`.
3. [x] ADR-F6.1 and this checklist updated; rollback = revert to `false`.
4. [ ] Operators: watch first PRs that touch readiness paths for false blocking after flip.

## Residual (not part of Wave C GO)

- Enabling weekly cron (`weekly-ops.md`)
- Destructive `repo-standard` consumer migration (F5.5)
- Fleet-wide callers outside machineroom
<<<<<<< HEAD
- Mutating release install / signature beyond `verify-release --dry-run`
=======
- Mutating host install outside `verify-release --install` temp-dir smoke extract
>>>>>>> origin/plan/readiness-f6-release-install
