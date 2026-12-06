# Plan: Readiness Engine F2 — adapters and offline audit

**Status:** F2 implementation  
**Branch:** `plan/readiness-f2`  
**Depends on:** F1 (`plan/readiness-f1`, PR #104)

## Objective

Ship a reproducible local audit path: discovery that reuses `scan_repo`, adapters activated only with PASS/FAIL/ERROR fixtures, and offline `audit` / `readiness` CLI. No VMs, no new scanner installs, and no suite runs against the 13 live repos (that is F3).

## Tasks

| ID     | Work                                                              | Done when                                                              |
| ------ | ----------------------------------------------------------------- | ---------------------------------------------------------------------- |
| F2.1   | `discovery.build_plan` via `scan_repo` + 13 synthetic profiles    | plan JSON with monorepo markers, draft profiles, adapter presence      |
| F2.2–4 | Activated adapters + inactive stubs                               | each activated adapter has PASS/FAIL/ERROR fixtures; inactive UNKNOWN  |
| F2.6   | CLI `audit` / `readiness` offline                                 | atomic `--out`, symlink escape exit 2, exit codes documented           |

## Activated adapters

- `structure` → `REPO-STRUCT-001`
- `junit` → `TEST-UNIT-001`
- `sarif` → `SEC-PRACTICE-001`
- `cyclonedx` → inventory + license allowlist (offline)
- `skills` → `SKILL-FORMAT-001` on mini-fixtures

## Non-goals

- Scorecard / Trivy / nextest / Playwright / Maven / MCP / LinkML / Arch-Debian execution
- Opening F3 pilots or reusable workflow callers
- Writing `roadmap.md` (F4)
