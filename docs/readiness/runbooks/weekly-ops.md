# Runbook — weekly ops (F6.3)

## Goals

Refresh maturity/security signals, expire stale evidence, refresh roadmaps — without issue storms or runaway CI cost.

## Cron draft (**disabled**)

Do **not** enable until human GO after F6.1.

```yaml
# DRAFT ONLY — keep commented / workflow `if: false`
# name: readiness-weekly
# on:
#   schedule:
#     - cron: "0 6 * * 1"  # Mondays 06:00 UTC
#   workflow_dispatch:
# jobs:
#   fleet-offline:
#     if: false  # explicit disable latch
#     ...
```

## Issue limits

| Control            | Limit                                      |
| ------------------ | ------------------------------------------ |
| New issues / run   | ≤ 5 proposals materialized (rest dry-run)  |
| Labels             | `readiness`, `debt` only                   |
| Dedup              | fingerprint match → update comment, no dup |
| Concurrent audits  | ≤ 3 products in parallel                   |
| Artifact retention | 14 days (informational workflow)           |

Roadmap CLI keeps `--dry-run` proposals by default; never auto-create GitHub issues from weekly jobs without approval.

## Operator checklist

1. Run offline audit on changed pilots or sample of fleet.
2. Diff `readiness.json` scores vs previous SHA; note TTL breaches.
3. File ≤5 issues from proposals with human review.
4. Confirm no readiness job in `ci-gate` required set unless GO recorded.
