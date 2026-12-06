# F0.2 — Canon map and dependency ownership

Generated: 2026-12-06 (UTC). Scope: read-only inspection of ADR, CLI, execution registry, and workflow `uses:` across the 13 inventory repos. No settings or releases were mutated.

## Ownership of the fleet canon (H01 closed)

| Decision                                                                             | Status   | Effect                                                                                                                                     |
| ------------------------------------------------------------------------------------ | -------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| [ADR-0016](../../architecture/decisions/ADR-0016-autoworkspace-host-del-canon.md)    | Accepted | Host of the fleet canon moved from `repo-standard` to the public pre-rename repo. Callers pin reusable workflows by full SHA on that host. |
| [ADR-0018](../../architecture/decisions/ADR-0018-rename-a-machineroom.md)            | Accepted | Rename the pre-8.0 host → `machineroom`. SSOT for naming in `tools/harness/naming.py`.                                                     |
| [ADR-0013](../../architecture/decisions/ADR-0013-check-unico-ci-gate.md)             | Accepted | Single required check name: `ci-gate` (`integration_id` 15368).                                                                            |
| [ADR-0012](../../architecture/decisions/ADR-0012-solo-dev-automerge-sin-revision.md) | Accepted | Squash auto-merge, 0 approvals, optional `hold` label.                                                                                     |
| [ADR-0007](../../architecture/decisions/ADR-0007-coverage-gate-opcional.md)          | Proposed | Coverage ≥70% / 80% critical as optional gate inside `test`, not a separate required check.                                                |

**Conclusion for F0:** do not open a new ADR about “who owns the canon”. H01 is already decided by ADR-0016 + ADR-0018. Any later ADR (next free id: ADR-0023) must be Proposed and limited to readiness-engine layout/CLI, not re-litigate host ownership.

## `repo-standard` consumer scan

Method: fetch each workflow under `.github/workflows/` of the 13 repos and parse `uses:` lines. Full dump: [`_uses-scan.json`](_uses-scan.json).

| Finding                                                                           | Evidence                                                                                                                                                     |
| --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Live remote consumer of `repo-standard` reusables                                 | Only `repo-standard` itself: `ci.yml` → `Soluciones-Alexendros/repo-standard/.github/workflows/reusable-static.yml@edf4145316d35fd58d3d1b98d631ca9d726a95e2` |
| Product repos pinning `repo-standard` / pre-rename host / `machineroom` reusables | **None** observed in the 68 workflow files scanned                                                                                                           |
| Local reusable callers                                                            | `machineroom` (self), `zedazo` (self)                                                                                                                        |
| `repo-standard` archive status                                                    | `archived=false` (API). Still not archived despite ADR-0016 intent.                                                                                          |
| Stale README on `repo-standard` (H06)                                             | Still references org `Iniciativas-Alexendros` and Notion/badge URLs under that name. Confirmed by reading `README.md` at commit `d50fe8c76ca3…`.             |

**Unknowns:** code-search API returned 0 hits for the same strings (treated as unreliable here). Docs, Renovate configs, and non-workflow references to `repo-standard` outside `.github/workflows/` were not exhaustively grepped across all trees. Cross-repo doc links remain UNKNOWN until a dedicated pass.

## Machineroom surfaces reused by the readiness proposal

| Surface                   | Path                                                                                    | Role in F0 / later phases                                                                                                                                                        |
| ------------------------- | --------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Operator CLI              | `tools/operator_cli.py`                                                                 | Subcommands today: `install`, `doctor`, `plan`, `status`, `run`. No `audit` / `readiness` / `roadmap` yet (those are F2+). Exit code `3` already used for blocked/clarify paths. |
| Execution registry        | `tools/execution/registry.yaml` (`schema_version: 2`)                                   | All product-mutating skill ops go through `run_registered`. Readiness adapters must register here before mutating.                                                               |
| Validation                | `tools/validate/{ci_gate,license_gate,release_coherence,skill_spec,…}.py`               | Reuse; H04 lives in `ci_gate.evaluate`.                                                                                                                                          |
| Discovery                 | `skills/project-status/scripts/{audit-repo.sh,scan_repo.py,check-product-structure.sh}` | Reuse for F2 discovery; do not duplicate.                                                                                                                                        |
| DoD catalog (human)       | `skills/project-definition-of-done/references/dod-criteria.md`                          | Source for YAML catalog in F1; Markdown remains generated.                                                                                                                       |
| Reusable workflows (host) | `.github/workflows/reusable-{python,node,rust,static,arch-canary}.yml`                  | Canon host copies; products currently use local CI, not remote pins.                                                                                                             |
| Stacks / templates        | `stacks/`, `templates/product/`                                                         | Fleet templates; readiness must not fork a second canon.                                                                                                                         |

## CLI contract note (for F2 design)

Current `machineroom` operator entrypoint (`tools/operator_cli.py`) exposes:

```text
machineroom install|doctor|plan|status|run
```

Proposed readiness commands from the zip (`audit`, `readiness`, `roadmap`, `verify-release`) are **not implemented**. Integrating them requires argparse compatibility and an explicit exit-code table that does not silently collide with existing `2`/`3` meanings. Contrast is deferred to F2.6 / ADR-0023 (Proposed).

## ADR gaps relevant to readiness (not decisions)

| Gap                         | Notes                                                                                      |
| --------------------------- | ------------------------------------------------------------------------------------------ |
| ADR-0015 (plan/* two-phase) | Listed as pending in the ADR index.                                                        |
| ADR-0007 still Proposed     | Coverage thresholds exist in canon prose; gate activation remains product-local.           |
| ADR-0013 checklist          | Ruleset “only `ci-gate`” and Unreleased BREAKING items still open in that ADR’s checklist. |

## Stop conditions carried forward

- Do not archive `repo-standard` until a human authorizes and remaining non-workflow references are inventoried.
- Do not pin product callers to machineroom reusables in F0.
- Do not implement `tools/readiness/` or change `ci_gate.py` in this phase.
