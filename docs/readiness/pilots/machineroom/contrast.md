# Contraste F3.1 — readiness vs `run-validation.sh`

**Audited SHA:** `8cd92ba43b8ed52f07528da2993c0295a03eb704` (Wave B)
**Validation:** `bash run-validation.sh --skip-pytest` → exit 0; adapter junit via `readiness.staging.offline` (`reports/junit.xml`).
**Readiness:** staging + `audit|readiness --offline` → valid=true; blocking_failures=0.

Classification legend: `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable`.

| Canonical gate / signal                         | Readiness criterion / adapter   | Readiness status | Classification  | Notes                                                                  |
| ----------------------------------------------- | ------------------------------- | ---------------- | --------------- | ---------------------------------------------------------------------- |
| `skill_spec.py` SPEC OK (18 skills)             | `SKILL-FORMAT-001` / `skills`   | PASS             | aligned         | Frontmatter mini-check matches catalog count                           |
| Pytest (readiness test slice → junit staging)   | `TEST-UNIT-001` / `junit`       | PASS             | aligned         | Full fleet pytest still via `run-validation.sh`; staging scoped        |
| Hygiene / README + CI present                   | `REPO-STRUCT-001` / `structure` | PASS             | aligned         | `scan_repo` markers                                                    |
| CI `semgrep` / CodeQL (workflows)               | `SEC-PRACTICE-001` / `sarif`    | PASS             | aligned         | Staged SARIF (`semgrep --sarif` or parseable fixture under `reports/`) |
| `ci_gate.py` fail-closed matrix                 | `CI-GATE-001` / `ci-gate`       | PASS             | aligned         | `reports/ci-gate.json` evaluated via `ci_gate.evaluate`                |
| Arch canary / PKGBUILD (CI distro-smoke)        | `DIST-ARCH-001` / `linux-arch`  | N/A              | not_applicable  | EXC-20251206-01 — offline VM adapter inactive; CI still owns smoke     |
| Release SBOM + `license_gate.py` (CI/release)   | `cyclonedx` adapter             | UNKNOWN          | pending_adapter | `syft` absent locally; no `bom.json`                                   |
| Coverage threshold (pipeline-python)            | `TEST-COV-001`                  | UNKNOWN          | pending_adapter | No coverage-report adapter in F2 (non-blocking)                        |
| `skill_links.py` / naming / release_coherence   | (none)                          | —                | not_applicable  | No matching readiness criterion in F1 catalog                          |
| Execution registry / contracts / harness matrix | (none)                          | —                | not_applicable  | Product-specific gates; out of F3.1 offline adapter set                |
| Inactive stubs (scorecard, trivy, nextest, …)   | inactive adapters               | UNKNOWN          | pending_adapter | Explicit F2 stubs; never PASS by absence                               |

## False positives / negatives

- None observed for activated adapters that produced a decided PASS/FAIL.
- `DIST-ARCH-001` is **N/A** with verified rule + exception, not PASS.

## Harness note

```bash
PYTHONPATH=tools uv run --project tools python -m readiness.staging.offline --repo .
PYTHONPATH=tools uv run --project tools python -m readiness.cli audit --repo . --offline --out /tmp/readiness-out --commit "$(git rev-parse HEAD)"
PYTHONPATH=tools uv run --project tools python -m readiness.cli readiness --repo . --evidence /tmp/readiness-out --json
```

`--out` must remain outside the checkout (CLI exit 2 otherwise). `reports/` stays gitignored.
