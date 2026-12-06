# F0.5 — H04 evidence (`ci_gate.evaluate` empty needs)

## Defect (logical, by reading)

[`tools/validate/ci_gate.py`](../../../../tools/validate/ci_gate.py) `evaluate(needs, allowed_skips, hold)` iterates `needs.items()`. When `needs == {}`, the loop never runs, `bad` stays empty, and the function returns `(0, "ci-gate: OK")`.

`main()` rejects missing / invalid / non-object `NEEDS_JSON`, but accepts the empty object `{}`.

## Caller of this repo

[`.github/workflows/ci.yml`](../../../../.github/workflows/ci.yml) job `ci-gate` declares a non-empty `needs:` list (15 jobs) with `if: always()`. This caller cannot omit the list today. A future or foreign caller that passes `toJSON(needs)` as `{}` would get a false PASS from the function.

## Reproduction (this session)

| Probe                                              | Result                                                                                   |
| -------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `evaluate({}, set(), False)`                       | `returncode=0`, `message=ci-gate: OK` — see [`evaluate-empty.json`](evaluate-empty.json) |
| `NEEDS_JSON='{}' python tools/validate/ci_gate.py` | exit `0`, stdout `ci-gate: OK` — see [`main-empty.stdout`](main-empty.stdout)            |
| Existing `test_ci_gate.py` (G07–G13)               | 8 passed — does **not** cover empty dict                                                 |
| File SHA-256                                       | `f25ca511caba6b5858e1f4114030367a37e8d033441a93b9e8c67d965da043b7`                       |
| Commit                                             | `4b817bfc0c2f9f37ab2004558a56dd56a23f8e47`                                               |

## What F0 deliberately does not do

- Does **not** change `ci_gate.py` (that is F1.1).
- Does **not** commit a red test that would fail CI before the fix.
- The test that requires an explicit required-job set and rejects `{}` belongs in F1.1 with a green suite after the fix.

## Verdict for planning

H04 is **confirmed** for the library function and CLI empty-object path. It is **not** demonstrated that the current machineroom caller can reach that path. Fix after F0, with fixtures for empty dict, missing required job, allowed/disallowed skip, cancel, hold, invalid JSON, and full success.
