# Contraste F3.2 — readiness vs `make validate` (Ilutex)

**Audited SHA:** `59b3d375785267479a696d6cd4ee1c2f301649cf`
**Validation:** `make validate` → exit 0 (`lint` + `test` + `smoke` + `check-version` + `check-installed`).
**Readiness:** `PYTHONPATH=<machineroom>/tools python -m readiness.cli audit|readiness --offline` → valid=true; blocking_failures=4 (all UNKNOWN, not FAIL).

Classification legend: `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable`.

| Canonical gate / signal                                   | Readiness criterion / adapter   | Readiness status | Classification  | Notes                                                                           |
| --------------------------------------------------------- | ------------------------------- | ---------------- | --------------- | ------------------------------------------------------------------------------- |
| README + CI workflows present                             | `REPO-STRUCT-001` / `structure` | PASS             | aligned         | `scan_repo` markers match Ilutex layout                                         |
| `cargo test` (via `make test`)                            | `TEST-UNIT-001` / `junit`       | UNKNOWN          | pending_adapter | Suite green locally; no JUnit XML without nextest; adapter inactive for nextest |
| `cargo fmt` / clippy / rustdoc / py_compile (`make lint`) | (none)                          | —                | not_applicable  | No F1 criterion for rustc lint facade                                           |
| `scripts/smoke.sh` (`make smoke`)                         | (none)                          | —                | not_applicable  | Product smoke; no matching readiness criterion                                  |
| `check-version.sh` / `check-installed.sh`                 | (none)                          | —                | not_applicable  | Version/install parity; out of F2 adapter set                                   |
| Skills catalog                                            | `SKILL-FORMAT-001` / `skills`   | UNKNOWN          | aligned         | Ilutex has no `skills/`; UNKNOWN is correct (not PASS)                          |
| CI Semgrep / CodeQL (workflows present)                   | `SEC-PRACTICE-001` / `sarif`    | UNKNOWN          | pending_adapter | No local SARIF; `semgrep` binary absent on host                                 |
| Release SBOM (CycloneDX in releases docs)                 | `cyclonedx` adapter             | UNKNOWN          | pending_adapter | `syft` absent locally; no `bom.json` in tree                                    |
| PKGBUILD / AUR / Omarchy packaging markers                | `DIST-ARCH-001` / `linux-arch`  | UNKNOWN          | pending_adapter | Adapter inactive (VM/chroot absent); discovery only                             |
| README `.deb` / Debian / Ubuntu install docs              | `debian` adapter                | UNKNOWN          | pending_adapter | Draft YAML says Debian not declared; do **not** credit support                  |
| Coverage threshold (draft ADR-0007)                       | `TEST-COV-001`                  | UNKNOWN          | pending_adapter | No coverage-report adapter in F2                                                |
| `CI-GATE-001`                                             | delivery criterion              | UNKNOWN          | pending_adapter | No ci-gate JSON evidence adapter yet                                            |
| Inactive stubs (scorecard, trivy, nextest, …)             | inactive adapters               | UNKNOWN          | pending_adapter | Explicit F2 stubs; never PASS by absence                                        |

## False positives / negatives

- None observed for activated adapters that produced a decided PASS/FAIL (`structure` only).
- Blocking UNKNOWN counts inflate `blocking_failures` without asserting product failure; treat as pending evidence, not release FAIL.
- Potential **false_negative** risk if someone equated `make validate` green with readiness GO: scores remain low because JUnit/SARIF/SBOM/Arch adapters lack artifacts — intentional.

## Draft YAML drift

[`docs/readiness/baseline/drafts/ilutex.yaml`](../../baseline/drafts/ilutex.yaml) stacks include `linux-arch` and channels `aur` / `npm`; `explicitly_not_declared` includes `debian_ubuntu_support`. README packaging table still documents `.deb` candidates — contrast as docs vs draft, without activating `debian`.

## Harness note

Ilutex `Makefile` does **not** invoke `python -m readiness.cli`. Pilot path is operator-explicit from Machineroom:

```bash
PYTHONPATH=<machineroom>/tools python -m readiness.cli audit \
  --repo /home/alexendros/Work/ilutex --offline \
  --out /tmp/readiness-ilutex-out \
  --commit "$(git -C /home/alexendros/Work/ilutex rev-parse HEAD)"
PYTHONPATH=<machineroom>/tools python -m readiness.cli readiness \
  --repo /home/alexendros/Work/ilutex --evidence /tmp/readiness-ilutex-out --json
```

`--out` must remain outside both checkouts (CLI exit 2 otherwise).
