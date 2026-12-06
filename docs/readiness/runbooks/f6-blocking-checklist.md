# F6.1 blocking checklist (post human GO)

Informative → required flip is **blocked** until explicit operator GO. This file is the ADR-style checklist; do not execute without that GO.

## Preconditions

- [ ] Wave 3 Track G merged (`reusable-readiness.yml` + informational caller)
- [ ] Wave 3 Track H merged (`verify-release --dry-run` + runbooks)
- [ ] Three pilots + fleet packs reviewed (machineroom, ilutex, afiladocs)
- [ ] Initial debt registered as issues / exceptions (not wiped)
- [ ] No `UNKNOWN`/`skip` treated as PASS in recent evidence
- [ ] Permissions reviewed (`contents: read`; no write tokens in readiness job)

## Flip steps (after GO)

1. ADR or decision note: date, approver, scope (this repo only vs fleet callers).
2. Add readiness job to `ci-gate` `needs` **and** `REQUIRED_JOBS` (or successor gate name).
3. Set `continue-on-error: false` on reusable inputs for required mode.
4. Path filter: keep or broaden per ADR; document fork-PR behavior.
5. Announce to operators; watch first N PRs for false blockers.
6. Rollback plan: `rollback.md` (remove from `REQUIRED_JOBS` first).

## Explicitly out of scope until separate GO

- Marking Definition of Done closed in `04-roadmap.md`
- F6.5 human certification sign-off
- Enabling weekly cron (`weekly-ops.md`)
- Destructive `repo-standard` consumer migration (F5.5)
