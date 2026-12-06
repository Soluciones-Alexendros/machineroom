# Plan: Readiness Engine F0 baseline

**Status:** F0 complete (baseline only). F1–F6 not started.  
**Branch:** `plan/readiness-f0`  
**Spec source:** `docs/readiness/` (from machineroom-readiness.zip v1.0, 2026-12-06)  
**Base:** `origin/main` @ `4b817bfc0c2f9f37ab2004558a56dd56a23f8e47`

## Objective

Pin a reproducible baseline for the Product Readiness Engine proposal without implementing the engine, without mutating consumer repos, and without fixing `ci_gate.py`.

## Deliverables (this increment)

| ID   | Artifact                                                                              | Acceptance                                                          |
| ---- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| F0.1 | [`docs/readiness/baseline/inventory.json`](../docs/readiness/baseline/inventory.json) | 13 repos with commit + tree SHA; unknowns explicit                  |
| F0.2 | [`docs/readiness/baseline/canon-map.md`](../docs/readiness/baseline/canon-map.md)     | ADR ownership cited; consumer scan; no new host-ownership ADR       |
| F0.3 | [`docs/readiness/baseline/drafts/`](../docs/readiness/baseline/drafts/)               | 13 YAML drafts marked `draft_inference`; maintainer review required |
| F0.4 | [`docs/readiness/baseline/tools.json`](../docs/readiness/baseline/tools.json)         | Pinned tools listed; proposed-only tools `not_run`                  |
| F0.5 | [`docs/readiness/baseline/h04/`](../docs/readiness/baseline/h04/)                     | Empty-needs PASS reproduced; no red CI test; no code fix            |

## Explicit non-goals

- No `config/readiness/` or `tools/readiness/` implementation.
- No change to [`tools/validate/ci_gate.py`](../tools/validate/ci_gate.py) (F1.1).
- No issues, settings, releases, or consumer repo edits.
- No PASS claimed for skipped / missing / `not_run` tools.
- Draft configs are **not** agreed product contracts.

## Findings carried to F1

1. **H04 confirmed** for `evaluate({}, …)` and `NEEDS_JSON={}`. Current machineroom caller lists 15 `needs`; cannot omit today.
2. **H01 closed by ADR-0016 + ADR-0018.** Next free ADR id is 0023 (layout/CLI only if needed).
3. **No product repo** currently pins `repo-standard` / `machineroom` reusables via remote `uses:` (scan of workflow files). Only `repo-standard` self-pins. Archive of `repo-standard` still requires human authorization.
4. **Machineroom tree SHA moved** vs zip snapshot (`f0b7ff83…` tree → commit `4b817bf…` / tree `be064448…`). Inventory is authoritative for this baseline.

## Stop

F0 ends here. Start F1 only after operator approval of this baseline and of the fail-closed `ci_gate` design.
