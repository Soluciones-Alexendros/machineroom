# Contraste F3.1 — readiness vs `run-validation.sh`

**Audited SHA:** `852d3a372c47f3343f4c29c19de59be693f0beee`  
**Validation:** `bash run-validation.sh --skip-pytest` → exit 0 (pytest covered separately: 817 passed → `reports/junit.xml` staging).  
**Readiness:** `PYTHONPATH=tools python -m readiness.cli audit|readiness --offline` → valid=true; blocking_failures=3 (all UNKNOWN, not FAIL).

Classification legend: `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable`.

| Canonical gate / signal                         | Readiness criterion / adapter   | Readiness status | Classification  | Notes                                                              |
| ----------------------------------------------- | ------------------------------- | ---------------- | --------------- | ------------------------------------------------------------------ |
| `skill_spec.py` SPEC OK (18 skills)             | `SKILL-FORMAT-001` / `skills`   | PASS             | aligned         | Frontmatter mini-check matches catalog count                       |
| Pytest suite (817 passed, junit staging)        | `TEST-UNIT-001` / `junit`       | PASS             | aligned         | Validation skipped pytest; suite run in same session for junit     |
| Hygiene / README + CI present                   | `REPO-STRUCT-001` / `structure` | PASS             | aligned         | `scan_repo` markers                                                |
| CI `semgrep` / CodeQL (present in workflows)    | `SEC-PRACTICE-001` / `sarif`    | UNKNOWN          | pending_adapter | No local SARIF; `semgrep` binary absent on host                    |
| Release SBOM + `license_gate.py` (CI/release)   | `cyclonedx` adapter             | UNKNOWN          | pending_adapter | `syft` absent locally; no `bom.json`                               |
| `ci_gate.py` fail-closed (unit tests + callers) | `CI-GATE-001`                   | UNKNOWN          | pending_adapter | No adapter yet for ci-gate JSON evidence                           |
| Arch canary / PKGBUILD (CI distro-smoke)        | `DIST-ARCH-001` / `linux-arch`  | UNKNOWN          | pending_adapter | Adapter inactive (VM absent); draft profile still lists linux-arch |
| Coverage threshold (pipeline-python)            | `TEST-COV-001`                  | UNKNOWN          | pending_adapter | No coverage-report adapter in F2                                   |
| `skill_links.py` / naming / release_coherence   | (none)                          | —                | not_applicable  | No matching readiness criterion in F1 catalog                      |
| Execution registry / contracts / harness matrix | (none)                          | —                | not_applicable  | Product-specific gates; out of F3.1 offline adapter set            |
| Inactive stubs (scorecard, trivy, nextest, …)   | inactive adapters               | UNKNOWN          | pending_adapter | Explicit F2 stubs; never PASS by absence                           |

## False positives / negatives

- None observed for activated adapters that produced a decided PASS/FAIL.
- Blocking UNKNOWN counts inflate `blocking_failures` without asserting product failure; treat as pending evidence, not release FAIL.

## Harness note

`run-validation.sh` and harness install/doctor paths do **not** invoke `python -m readiness.cli`. Grok Build / Codex / OpenCode skill routing likewise does not auto-run the auditor. F3.1 pilot path is operator-explicit:

```bash
uv run --project tools pytest --junitxml=reports/junit.xml -q
PYTHONPATH=tools python -m readiness.cli audit --repo . --offline --out /tmp/readiness-out --commit "$(git rev-parse HEAD)"
PYTHONPATH=tools python -m readiness.cli readiness --repo . --evidence /tmp/readiness-out --json
```

`--out` must remain outside the checkout (CLI exit 2 otherwise).
