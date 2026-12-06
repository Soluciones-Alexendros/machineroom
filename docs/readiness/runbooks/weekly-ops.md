# Runbook — weekly ops (F6.3)

## Goals

Refresh maturity/security signals, expire stale evidence, refresh roadmaps — without issue storms or runaway CI cost.

## Cron (**enabled** — Wave H GO 2026-12-06)

Workflow: [`.github/workflows/readiness-weekly.yml`](../../../.github/workflows/readiness-weekly.yml)

| Trigger             | Behavior                                               |
| ------------------- | ------------------------------------------------------ |
| `schedule`          | Mondays 06:00 UTC (`0 6 * * 1`)                        |
| `workflow_dispatch` | Same pipeline; `product` input locked to `machineroom` |

Scope (safe rollout): **machineroom self-audit only** via `reusable-readiness.yml` + `readiness.cli roadmap --dry-run`. Fleet products stay manual until per-product GO.

### Disable latch (rollback without deleting workflow)

1. **Preferred:** repository variable `READINESS_WEEKLY_DISABLED` = `true` → scheduled runs skip; `workflow_dispatch` still works for smoke tests.
2. **Hard stop:** set job `fleet-offline` / `roadmap` `if: false` in `readiness-weekly.yml` (revert Wave H PR).
3. **Evidence:** weekly artifacts are informational (14-day retention); do not treat cron failure as `ci-gate` regression.

Re-enable: unset or set `READINESS_WEEKLY_DISABLED` to `false`, or restore the workflow `if` conditions from the Wave H commit.

## Issue limits

| Control            | Limit                                      |
| ------------------ | ------------------------------------------ |
| New issues / run   | ≤ 5 proposals materialized (rest dry-run)  |
| Labels             | `readiness`, `debt` only                   |
| Dedup              | fingerprint match → update comment, no dup |
| Concurrent audits  | ≤ 3 products in parallel (`max-parallel`)  |
| Artifact retention | 14 days (informational workflow)           |

Roadmap CLI keeps `--dry-run` proposals by default; **never** auto-create GitHub issues from weekly jobs without approval. The workflow verifies `dry_run=true` and `github_issue=null` on every proposal.

## Operator checklist

1. Run offline audit on changed pilots or sample of fleet.
2. Diff `readiness.json` scores vs previous SHA; note TTL breaches.
3. File ≤5 issues from proposals with human review.
4. Confirm no readiness job in `ci-gate` required set unless GO recorded.
