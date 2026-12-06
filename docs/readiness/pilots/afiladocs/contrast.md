# Contraste F3.3 — readiness vs fachada local Afiladocs

**Audited SHA:** `20d35eafe9ef003f84aa5f4094f2734b273823ed`
**Validation facade (documented, not executed this session):** `make validate` / `pnpm run validate` / `pnpm run ci:local` → `check:env` + `typecheck` + `lint` + `test:coverage` + `build` + `smoke`. Status: `not_run` (no `node_modules` in the shallow checkout used for offline audit).
**Readiness:** `PYTHONPATH=<machineroom>/tools python -m readiness.cli audit|readiness --offline` → valid=true; blocking_failures=3 (all UNKNOWN, not FAIL).

Classification legend: `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable` | `not_run`.

| Canonical gate / signal                          | Readiness criterion / adapter   | Readiness status | Classification  | Notes                                                                                                                                                   |
| ------------------------------------------------ | ------------------------------- | ---------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| README + CI workflows present                    | `REPO-STRUCT-001` / `structure` | PASS             | aligned         | `scan_repo` markers match Afiladocs layout                                                                                                              |
| `pnpm test` / `pnpm run test:coverage` (Vitest)  | `TEST-UNIT-001` / `junit`       | UNKNOWN          | pending_adapter | Vitest reporters are text/json/html/cobertura — **no** JUnit under `junit.xml`, `test-results/junit.xml`, or `reports/junit.xml`. Never PASS by absence |
| `pnpm run test:e2e` (Playwright)                 | `playwright` adapter            | UNKNOWN          | pending_adapter | Adapter **inactive** by F3.3 policy; Playwright reporters are html/list, not adapter evidence paths                                                     |
| Coverage gate (≥70 % críticos, draft ADR-0007)   | `TEST-COV-001`                  | UNKNOWN          | pending_adapter | Cobertura/json under `coverage/` when suite runs; no F2 coverage-report adapter consumes them yet                                                       |
| `pnpm run typecheck` / `lint` / `check:env`      | (none)                          | —                | not_applicable  | No F1 criterion for tsc/eslint/.env.example facade                                                                                                      |
| `pnpm run smoke` / `pnpm run build`              | (none)                          | —                | not_applicable  | Product smoke/build; no matching readiness criterion                                                                                                    |
| Skills catalog                                   | `SKILL-FORMAT-001` / `skills`   | UNKNOWN          | aligned         | Afiladocs has no `skills/`; UNKNOWN is correct (not PASS)                                                                                               |
| CI security (gitleaks + osv-scanner in `ci.yml`) | `SEC-PRACTICE-001` / `sarif`    | UNKNOWN          | pending_adapter | No local SARIF artifact; gitleaks/osv are not SARIF adapters in F2                                                                                      |
| SCA / SBOM                                       | `cyclonedx` adapter             | UNKNOWN          | pending_adapter | `syft` absent; no `bom.json` / `reports/bom.json`                                                                                                       |
| `CI-GATE-001`                                    | delivery criterion              | UNKNOWN          | pending_adapter | No ci-gate JSON evidence adapter yet                                                                                                                    |
| RLS / migrations / pgTAP fixtures                | (none)                          | —                | pending_adapter | Roadmap F3.3 debt; out of offline F2 adapter set                                                                                                        |
| `PRODUCCION-P0.md` incident checklist            | (none)                          | —                | not_applicable  | Ops runbook, not scored criterion; conversion deferred                                                                                                  |
| Inactive stubs (`playwright`, `trivy`, `osv`, …) | inactive adapters               | UNKNOWN          | pending_adapter | Explicit F2 stubs; never PASS by absence                                                                                                                |
| Local `make validate` green this session         | (facade)                        | —                | not_run         | Shallow clone without `node_modules`; offline pilot does not substitute suite PASS                                                                      |

## False positives / negatives

- None observed for activated adapters that produced a decided PASS/FAIL (`structure` only).
- Blocking UNKNOWN counts inflate `blocking_failures` without asserting product failure; treat as pending evidence, not release FAIL.
- Potential **false_negative** risk if someone equated a future green `pnpm validate` with readiness GO: scores stay low while JUnit/SARIF/SBOM/Playwright adapters lack artifacts or stay inactive — intentional.

## Draft YAML drift

[`docs/readiness/baseline/drafts/afiladocs.yaml`](../../baseline/drafts/afiladocs.yaml) stacks `node` / `web` / `datos`; discovery draft profiles here are `common`, `node`, `web` (no `datos` profile id in F2 offline set). `explicitly_not_declared` includes `debian_ubuntu_support` — adapter `debian` stays inactive → UNKNOWN.

## Harness note

Afiladocs `Makefile` / `pnpm` scripts do **not** invoke `python -m readiness.cli`. Pilot path is operator-explicit from Machineroom:

```bash
PYTHONPATH=<machineroom>/tools python -m readiness.cli audit \
  --repo <afiladocs-checkout> --offline \
  --out /tmp/machineroom-afiladocs-out \
  --commit "$(git -C <afiladocs-checkout> rev-parse HEAD)"
PYTHONPATH=<machineroom>/tools python -m readiness.cli readiness \
  --repo <afiladocs-checkout> --evidence /tmp/machineroom-afiladocs-out --json
```

`--out` must remain outside both checkouts (CLI exit 2 otherwise). Do not activate the `playwright` adapter for this pilot.
