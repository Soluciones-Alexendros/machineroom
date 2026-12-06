# F3.4 — Cross-pilot synthesis (Machineroom / Ilutex / Afiladocs)

Offline pilots only. Not a release GO. Human review (DoD / F6.5) remains open.

Sources (merged on `main`):

| Pilot            | Path                           | PR   | Audited SHA                                |
| ---------------- | ------------------------------ | ---- | ------------------------------------------ |
| F3.1 Machineroom | [`machineroom/`](machineroom/) | #109 | `852d3a372c47f3343f4c29c19de59be693f0beee` |
| F3.2 Ilutex      | [`ilutex/`](ilutex/)           | #110 | `59b3d375785267479a696d6cd4ee1c2f301649cf` |
| F3.3 Afiladocs   | [`afiladocs/`](afiladocs/)     | #112 | `20d35eafe9ef003f84aa5f4094f2734b273823ed` |

Classification legend (from each `contrast.md`): `aligned` | `pending_adapter` | `false_positive` | `false_negative` | `not_applicable` | `not_run`.

**Rule:** absence, skip, inactive adapter, or `UNKNOWN` is never PASS.

## Snapshot

| Field                    | Machineroom                                                                  | Ilutex                   | Afiladocs                                                             |
| ------------------------ | ---------------------------------------------------------------------------- | ------------------------ | --------------------------------------------------------------------- |
| Local facade             | `run-validation.sh --skip-pytest` → exit 0; pytest 817 green (staging junit) | `make validate` → exit 0 | `make validate` / `pnpm validate` → **`not_run`** (no `node_modules`) |
| Readiness `valid`        | true                                                                         | true                     | true                                                                  |
| Scores R / E / D         | 34.78 / 34.78 / 23.0                                                         | 10.0 / 10.0 / 20.0       | 13.33 / 13.33 / 15.0                                                  |
| Blocking failures        | 3 (all UNKNOWN)                                                              | 4 (all UNKNOWN)          | 3 (all UNKNOWN)                                                       |
| Pending criteria         | 4                                                                            | 5                        | 4                                                                     |
| Maturity                 | P1                                                                           | P1                       | P1                                                                    |
| Policy digest            | `sha256:0da963c8…ed3b` (shared)                                              | same                     | same                                                                  |
| Decided PASS (activated) | structure, junit, skills                                                     | structure only           | structure only                                                        |
| Decided FAIL             | none                                                                         | none                     | none                                                                  |

Scores are **not** comparable across products as fleet rankings: different profiles, artifact availability, and suite wiring. Machineroom is higher only because this checkout produced JUnit + skills evidence.

## Cross-table — scored criteria

| Criterion / signal                                                                                           | Adapter      | Machineroom               | Ilutex                    | Afiladocs                                  | Cross classification                                                                                                                         |
| ------------------------------------------------------------------------------------------------------------ | ------------ | ------------------------- | ------------------------- | ------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `REPO-STRUCT-001`                                                                                            | `structure`  | PASS / aligned            | PASS / aligned            | PASS / aligned                             | **aligned** — README + workflows detected on all three                                                                                       |
| `TEST-UNIT-001`                                                                                              | `junit`      | PASS / aligned            | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | Machineroom aligned (staging junit). Ilutex/Afiladocs: green or documented suites **without** JUnit paths → pending (nextest / Vitest→junit) |
| `SKILL-FORMAT-001`                                                                                           | `skills`     | PASS / aligned            | UNKNOWN / aligned         | UNKNOWN / aligned                          | Catalog present only on Machineroom; UNKNOWN elsewhere is correct (not PASS)                                                                 |
| `SEC-PRACTICE-001`                                                                                           | `sarif`      | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | No local SARIF; host tools / CI formats not wired to adapter                                                                                 |
| `CI-GATE-001`                                                                                                | (none yet)   | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | No ci-gate JSON evidence adapter                                                                                                             |
| `TEST-COV-001`                                                                                               | (none)       | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | No coverage-report adapter in F2                                                                                                             |
| `DIST-ARCH-001`                                                                                              | `linux-arch` | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | — (not in scored set)                      | Adapter inactive (VM/chroot). Roadmap F3.2 VM debt stays pending                                                                             |
| CycloneDX / SBOM                                                                                             | `cyclonedx`  | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | `syft` / `bom.json` absent locally                                                                                                           |
| Inactive stubs (`scorecard`, `trivy`, `osv`, `nextest`, `playwright`, `maven`, `mcp`, `linkml`, `debian`, …) | stubs        | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter | UNKNOWN / pending_adapter                  | Explicit F2 stubs; never PASS by absence                                                                                                     |
| Product lint/smoke/version facades                                                                           | —            | not_applicable            | not_applicable            | not_applicable                             | No F1 criterion for rustc/tsc/eslint/smoke/install parity                                                                                    |
| Afiladocs Vitest/Playwright/RLS / `PRODUCCION-P0`                                                            | —            | —                         | —                         | pending_adapter / not_applicable / not_run | Roadmap F3.3 long-form debt; offline pilot does not invent suite PASS                                                                        |
| Ilutex Debian / `.deb` docs vs draft                                                                         | `debian`     | —                         | UNKNOWN / pending_adapter | —                                          | Draft `explicitly_not_declared`; do **not** credit support                                                                                   |

## False positives / false negatives

| Class                                      | Observed?       | Detail                                                                                                                                                                                                 |
| ------------------------------------------ | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `false_positive`                           | **None**        | No activated adapter returned PASS/FAIL incorrectly against a decided local signal.                                                                                                                    |
| `false_negative` (risk, not observed FAIL) | Documented only | Equating a green product facade (`make validate` / future `pnpm validate`) with readiness GO would understate gaps: JUnit/SARIF/SBOM/Arch/Playwright still UNKNOWN. Intentional fail-closed behaviour. |
| Blocking UNKNOWN inflation                 | All three       | `blocking_failures` count UNKNOWNs; treat as pending evidence, **not** product FAIL.                                                                                                                   |

## Mandatory criteria — PASS or pending explicit

Acceptance for F3.4: every obligatory criterion is either proven PASS or explicitly pending.

| Criterion          | Status across pilots                    | Disposition                                                      |
| ------------------ | --------------------------------------- | ---------------------------------------------------------------- |
| `REPO-STRUCT-001`  | PASS ×3                                 | Proven                                                           |
| `TEST-UNIT-001`    | PASS (MR) / UNKNOWN (Ilutex, Afiladocs) | Pending adapter/artifact for Rust/Node suites                    |
| `SKILL-FORMAT-001` | PASS (MR) / UNKNOWN (others, correct)   | Proven where catalog exists; N/A-style UNKNOWN elsewhere         |
| `SEC-PRACTICE-001` | UNKNOWN ×3                              | Pending SARIF / CI artifact bridge                               |
| `CI-GATE-001`      | UNKNOWN ×3                              | Pending evidence adapter                                         |
| `TEST-COV-001`     | UNKNOWN ×3                              | Pending coverage adapter                                         |
| `DIST-ARCH-001`    | UNKNOWN (MR, Ilutex)                    | Pending VM/chroot activation (backlog; out of offline DoD slice) |

No criterion was marked PASS without adapter evidence in this session.

## Evidence quality, cost, performance

| Theme            | Finding                                                                                                                                             |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Evidence quality | Redacted JSON packs are reproducible from SHA + CLI; `--out` outside checkouts. Secrets not observed in committed pilots.                           |
| Artifact gap     | Only Machineroom staged JUnit into adapter paths. Ilutex needs nextest (or cargo JUnit). Afiladocs Vitest/Playwright reporters do not hit F2 paths. |
| Cost             | Offline pilots: no Scorecard/Trivy/cloud SCA; host binaries often absent → cheap UNKNOWN, not paid FAIL.                                            |
| Performance      | Not benchmarked; CLI audit is local inventory + adapter stubs. VM/QEMU paths deferred (cost/latency).                                               |
| CI contrast      | Workflows exist on all three; local offline path does not replay CI jobs. Security CI (Semgrep/CodeQL/gitleaks/osv) ≠ local SARIF adapter.          |

## Shared themes → preliminary corrective roadmap (input to F4)

1. **JUnit bridge** for Rust (`nextest` or cargo reporter) and Node (Vitest junit reporter into `reports/junit.xml` / documented paths).
2. **SARIF / SBOM bridges** from CI artifacts or local `semgrep`/`syft` when operators opt in — still UNKNOWN until artifacts exist.
3. **`CI-GATE-001` evidence adapter** so fail-closed gate JSON can score without inventing PASS.
4. **Coverage adapter** before treating `TEST-COV-001` as decided.
5. Keep **`linux-arch` / `debian` / `playwright` inactive** until real targets + auth; Ilutex Debian docs remain non-credit; Afiladocs Playwright off by policy.
6. Do **not** rank fleet products by R/E/D until profile denominators and evidence age are published (F5.6).

## Human stop

This synthesis closes the **agent** F3.4 deliverable (cross-table + explicit pendings). Formal acceptance of the three-pilot DoD bullet still needs operator GO (see programme stop humano / F6.5). Do not flip readiness to `ci-gate` blocking from this document alone.
