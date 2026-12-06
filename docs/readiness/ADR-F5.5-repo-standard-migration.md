# ADR — F5.5 `repo-standard` consolidation (migration plan)

- Status: Proposed
- Date: 2026-12-06
- Scope: inventory + pilot callers; **no archive** in this decision

## Context

ADR-0016 moved the fleet canon host to `machineroom`. `Soluciones-Alexendros/repo-standard` remains `archived=false` with a self-referential reusable pin. F0.2 found **no** product repo pinning `repo-standard` workflows remotely.

## Decision

1. **Do not archive** `repo-standard` until operator GO and a second pass on non-workflow references (docs, templates, bookmarks).
2. Treat F5.5 workflow migration as **complete for practical purposes** when the inventory in [`fleet/CALLERS.md`](fleet/CALLERS.md) stays accurate and no remote `uses:` pins appear in quarterly rescans.
3. Fleet readiness adoption uses `reusable-readiness.yml` + `engine-ref` (see `stacks/readiness/ci.yml`), pilots **loghub** then **protonsuite-tools**, informational mode first.
4. Preserve `repo-standard` tags/releases for compatibility until archive; no force-push or history rewrite.

## Consequences

- F5.5 roadmap tick stays **open** until archive authorization + reference burn-down; inventory and pilot callers are sufficient progress for Wave I∥J.
- Machineroom hosts the readiness engine checkout for cross-repo jobs (dual checkout in `reusable-readiness.yml`).

## Acceptance (future GO)

- `gh api repos/Soluciones-Alexendros/repo-standard --jq .archived` → `true` with operator note in org policy.
- Zero remote `uses:` to `repo-standard/.github/workflows/*` outside archived repo.
- Fleet pilot table in `CALLERS.md` shows ≥2 products with merged informational callers.
