# Readiness criteria reference

Generated from `config/readiness/`. Do not edit by hand; regenerate with:

```bash
uv run --project tools python tools/readiness/reporting/generate_reference.py --write
```

policy_digest: `sha256:0da963c870865682cb1730c77827a4d21f8df2936460877f9ab2e58dec30ed3b`

## Criteria

| ID | Title | Domain | Weight | Blocking | Required for | Applies to | Evaluator |
| --- | --- | --- | ---: | --- | --- | --- | --- |
| `CI-GATE-001` | ci-gate fail-closed with explicit required jobs | delivery | 5 | yes | P0, P1, P2 | common | `ci_gate_fail_closed` |
| `DIST-ARCH-001` | Declared Arch package installs cleanly | distribution | 5 | yes | P1, P2 | linux-arch | `all_declared_targets_pass` |
| `REPO-STRUCT-001` | Product structure checks pass | completeness | 2 | yes | P0, P1, P2 | common | `structure_present` |
| `SEC-PRACTICE-001` | Security scanning practices present | security | 3 | yes | P1, P2 | common | `security_practices_present` |
| `SKILL-FORMAT-001` | Skill frontmatter and links validate | skills | 3 | yes | P1, P2 | skills | `skill_frontmatter_valid` |
| `TEST-COV-001` | Coverage meets agreed thresholds | testing | 2 | no | P1, P2 | rust, node, python, java | `coverage_meets_minimum` |
| `TEST-UNIT-001` | Unit test suites pass | testing | 3 | yes | P1, P2 | rust, node, python, java | `all_required_test_suites_pass` |

## Profiles

- **common**: `REPO-STRUCT-001`, `CI-GATE-001`, `SEC-PRACTICE-001`
- **java**: `TEST-UNIT-001`, `TEST-COV-001`
- **linux-arch**: `DIST-ARCH-001`
- **node**: `TEST-UNIT-001`, `TEST-COV-001`
- **python**: `TEST-UNIT-001`, `TEST-COV-001`
- **release**: `CI-GATE-001`, `SEC-PRACTICE-001`
- **rust**: `TEST-UNIT-001`, `TEST-COV-001`
- **skills**: `SKILL-FORMAT-001`
- **web**: `TEST-UNIT-001`
