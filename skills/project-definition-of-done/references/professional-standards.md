---
description: "Professional standards and frameworks for technical debt and Definition of Done. Use when mapping local metrics to industry benchmarks or justifying ratings."
connections: [tech-debt-metrics, dod-criteria]
---

# Professional Standards & Benchmarks

Validated references for technical debt measurement and quality gates. Prefer these when assigning ratings or thresholds.

## SQALE Method (Software Quality Assessment based on Lifecycle Expectations)
- Origin: Jean-Louis Letouzey.
- Maps detected issues to estimated remediation effort (principal).
- **Technical Debt Ratio (TDR)** = (Remediation Cost / Development Cost) × 100.
- Development Cost commonly approximated as LOC × cost-per-line (Sonar default: 30 min/line).
- Widely implemented by SonarQube and similar tools.
- Reference: SQALE method literature and SonarQube documentation.

## SonarQube Maintainability Ratings (TDR-based)
| Rating | TDR |
|--------|-----|
| A | ≤ 5% |
| B | 5% to < 10% |
| C | 10% to < 20% |
| D | 20% to < 50% |
| E | ≥ 50% |

Sonar Quality Gate (new code typical defaults):
- Coverage ≥ 80%
- Duplicated lines density ≤ 3%
- No new bugs / vulnerabilities
- Cognitive complexity rule (S3776) flags functions > 15

## DORA Metrics (as debt interest proxies)
From the DORA research program (dora.dev):
- **Lead time for changes**: commit → production.
- **Deployment frequency**.
- **Change failure rate**: % of deployments causing immediate remediation.
- **Time to restore service** (MTTR).

Elite performers typically show: lead time < 1 day, multiple deploys/day, change failure rate 0–15%, MTTR < 1 hour.
Use when git/CI data or deployment history is available. High failure rate or long lead time often correlates with accumulated debt.

## CISQ / OMG Automated Technical Debt
- CISQ (Consortium for IT Software Quality) defines Automated Technical Debt measures.
- Published as an OMG standard.
- Estimates effort to remediate weaknesses against CISQ quality standards (reliability, security, performance efficiency, maintainability).
- Useful portfolio-level view; maps well to static analysis findings.

## ISO/IEC 25010 Software Product Quality Model
Relevant characteristics for DoD and debt:
- Maintainability (modularity, reusability, analysability, modifiability, testability)
- Reliability
- Security
- Performance efficiency

Local metrics (complexity, duplication, coverage, dependency health) are proxies for Maintainability and Reliability.

## Maintainability Index (MI)
Composite score (0–100) combining Halstead volume, cyclomatic complexity, and LOC.
Higher is better. Common thresholds: >85 good, 65–85 moderate, <65 poor.
Available in some static analysis tools (Visual Studio, certain linters).

## Practical Mapping Guidance
| Local Signal | Professional Proxy | Action Threshold |
|--------------|--------------------|------------------|
| TDR estimate > 10% | Sonar C or worse | Prioritize smell reduction |
| Cognitive/cyclomatic > 15–20 on critical paths | Sonar S3776 / high complexity | Refactor |
| Duplication > 3% | Sonar Quality Gate | Extract common code |
| Coverage < 70–80% on new/changed code | Sonar Quality Gate | Add tests before merge |
| High/critical CVEs or major outdated deps | CISQ security / reliability | Update + audit in CI |
| High churn + high complexity | DORA lead-time drag | Stabilize or rewrite hotspots |

Always cite the standard or tool when reporting a rating. Local estimates are approximations; recommend integrating SonarQube, CodeQL, or equivalent in CI for authoritative numbers.