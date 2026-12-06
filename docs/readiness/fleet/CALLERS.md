# Fleet callers — `repo-standard` inventory and readiness adoption

Wave I∥J (2026-12-06). **Non-destructive:** no archive of `repo-standard`, no mass migration of stack reusables in this wave.

## Canon host (today)

| Host                                  | Role                                                                   |
| ------------------------------------- | ---------------------------------------------------------------------- |
| `Soluciones-Alexendros/machineroom`   | Fleet canon + `tools/readiness/` engine                                |
| `Soluciones-Alexendros/repo-standard` | Legacy mirror (`archived=false`); self-pins `reusable-static.yml` only |

Ownership is already decided: [ADR-0016](../../architecture/decisions/ADR-0016-autoworkspace-host-del-canon.md), [ADR-0018](../../architecture/decisions/ADR-0018-rename-a-machineroom.md). See [ADR-F5.5-repo-standard-migration](../ADR-F5.5-repo-standard-migration.md) for F5.5 closure criteria.

## `repo-standard` consumer inventory (F5.5)

Sources: F0.2 [`baseline/canon-map.md`](../baseline/canon-map.md), [`baseline/_uses-scan.json`](../baseline/_uses-scan.json) (68 workflow files × 13 repos, 2026-12-06), GitHub API `repos/Soluciones-Alexendros/repo-standard` (`archived=false`).

| Consumer class                                                            | Count                 | Evidence                                                   |
| ------------------------------------------------------------------------- | --------------------- | ---------------------------------------------------------- |
| Remote `uses:` pin to `repo-standard/.github/workflows/*`                 | **1**                 | Only `repo-standard` → `reusable-static.yml@edf41453…`     |
| Product repos pinning `machineroom` reusables via remote `uses:`          | **0** in scan         | Fleet products use local CI or third-party actions         |
| `machineroom` in-repo references to `repo-standard` (docs/archives/plans) | **Historical**        | Not workflow consumers; grep in this repo                  |
| Renovate / template / README on `repo-standard`                           | Stale org names (H06) | [`fleet/repo-standard/STATUS.md`](repo-standard/STATUS.md) |

**Unknowns (not blocking inventory):** org-wide `gh search code` returned 0 (treated unreliable); non-workflow doc links in external repos not exhaustively grepped.

**F5.5 conclusion:** Workflow migration risk is **low** (no foreign pins). Archive remains blocked until: (1) operator authorization, (2) non-workflow reference pass, (3) compat tags if any external clone still uses template URL.

## Readiness reusable (`reusable-readiness.yml`)

Host path: `.github/workflows/reusable-readiness.yml` on `machineroom`.

Cross-repo callers must pass:

- Workflow pin: full commit SHA (same as `engine-ref` input).
- `engine-ref`: checkout of `tools/` (dual checkout for fleet repos).
- Defaults: `offline: true`, `fail-on-blocking: false`, `continue-on-error: true` for pilot (do **not** add to `ci-gate` until debt burn-down + GO).

Template: [`stacks/readiness/ci.yml`](../../../stacks/readiness/ci.yml).

### Pin bump recipe

1. Merge change on `machineroom` `main`.
2. `ENGINE_SHA="$(git rev-parse origin/main)"`
3. In product repo, set **both**:
   - `uses: Soluciones-Alexendros/machineroom/.github/workflows/reusable-readiness.yml@${ENGINE_SHA}`
   - `with.engine-ref: ${ENGINE_SHA}`
4. Open product PR; verify job `readiness-audit` uploads artifact `readiness-out`.
5. Record SHA in this file (table below) when pilots land.

## Pilot order (Wave J)

| Order | Repo                | Rationale                                                       | Fleet caller PR          |
| ----- | ------------------- | --------------------------------------------------------------- | ------------------------ |
| 1     | `loghub`            | Rust integration; offline pack exists; no `ci-gate` yet         | See tracking table       |
| 2     | `protonsuite-tools` | Node/MCP; heavy CI but caller is separate workflow              | See tracking table       |
| 3     | `zedazo`            | Local reusable self-host; adopt after 1–2 prove engine checkout | Checklist only           |
| —     | Web wave (F5.2)     | `evidence_request` first                                        | No caller until journeys |

**Out of scope this wave:** requiring readiness in foreign `ci-gate`, flipping `fail-on-blocking: true` on fleet, archiving `repo-standard`.

## Tracking

| Repo                | `reusable-readiness` SHA                   | PR                                                                          | Notes                                                                                                      |
| ------------------- | ------------------------------------------ | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `machineroom`       | self `./reusable-readiness.yml`            | F6.1 (#118)                                                                 | Required via path filter + `ci-gate`                                                                       |
| `loghub`            | `67dd230f13f0551953393dd6ca36d9bab2ff08f0` | [#19](https://github.com/Soluciones-Alexendros/loghub/pull/19)              | informational; bump SHA after [#125](https://github.com/Soluciones-Alexendros/machineroom/pull/125) merges |
| `protonsuite-tools` | `67dd230f13f0551953393dd6ca36d9bab2ff08f0` | [#144](https://github.com/Soluciones-Alexendros/protonsuite-tools/pull/144) | same pin; not in `ci-gate`                                                                                 |

## Pilot checklist (per product)

- [ ] Add `.github/workflows/readiness.yml` from `stacks/readiness/ci.yml` with pinned SHA + `engine-ref`.
- [ ] `continue-on-error: true`; **omit** from `ci-gate` `needs`.
- [ ] First green run: download `readiness-out` artifact; file blocking UNKNOWN debt (expected).
- [ ] Optional: ingest artifact into `docs/readiness/fleet/<product>/` on maintainer GO only.
- [ ] Later GO: set `continue-on-error: false`, then (separate GO) `fail-on-blocking: true`.

## Rollback

Revert product PR (drop workflow file) or pin caller to previous `ENGINE_SHA`. See [runbooks/rollback.md](../runbooks/rollback.md).
