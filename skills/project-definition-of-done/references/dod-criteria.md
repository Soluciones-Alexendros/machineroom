---
description: "Standard Definition of Done criteria for software repositories. Use when contrasting current project state against Done."
connections: [output-template]
---

# Definition of Done — Criteria Catalog

Use this catalog to evaluate a repository. Adapt criteria to project type (library, service, frontend, monorepo, etc.). Mark each as **Met**, **Partial**, or **Missing**.

## 1. Code Completeness
| Criterion | What to check |
|-----------|---------------|
| Acceptance criteria implemented | Features match stated requirements (README, issues, specs) |
| No TODOs / FIXMEs in critical paths | Grep for TODO, FIXME, XXX in source |
| Dead code removed | Unused files, commented-out blocks |
| Branch is clean | `git status` clean or only intentional changes |

## 2. Testing
| Criterion | What to check |
|-----------|---------------|
| Unit tests exist and pass | Test runner succeeds (pytest, jest, go test, cargo test, etc.) |
| Coverage adequate | ≥70% if configured; core paths covered |
| Integration / E2E tests | Present for critical flows when applicable |
| Tests are deterministic | No flaky tests; CI green |

## 3. Quality Gates
| Criterion | What to check |
|-----------|---------------|
| Linter / formatter clean | eslint, ruff, clippy, golangci-lint, etc. pass |
| Type checker clean | mypy, tsc, etc. (if used) |
| Static analysis / SAST | Bandit, Semgrep, or CI security step passes |
| No high/critical vulnerabilities | Dependabot, Snyk, or `npm audit` / `cargo audit` clean |

## 4. Documentation
| Criterion | What to check |
|-----------|---------------|
| README up to date | Install, usage, architecture, contributing |
| API / public surface documented | Docstrings, OpenAPI, TypeDoc, etc. |
| CHANGELOG or release notes | Exists and recent |
| Architecture Decision Records | Present if non-trivial decisions exist |

## 5. Delivery & Operations
| Criterion | What to check |
|-----------|---------------|
| CI pipeline exists and green | `.github/workflows`, GitLab CI, CircleCI, etc. |
| Build succeeds | `npm run build`, `cargo build`, `go build`, etc. |
| Container / packaging | Dockerfile, pyproject, package.json scripts |
| Deployment path clear | Staging environment or release process documented |
| Observability | Logs, metrics, health checks (for services) |

## 6. Collaboration & Process
| Criterion | What to check |
|-----------|---------------|
| Code review completed | PR approved or self-reviewed for solo |
| License present | LICENSE file |
| Contributing guidelines | CONTRIBUTING.md |
| Issue / PR templates | `.github/` templates |

## Scoring Guidance
- **Met**: Evidence present and verified (tests pass, file exists and is current).
- **Partial**: Artifact exists but incomplete, outdated, or not verified.
- **Missing**: No evidence found.

Prioritize gaps that block "Done": failing tests, missing CI, critical security issues, absent README.