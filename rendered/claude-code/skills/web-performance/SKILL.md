---
name: web-performance
description: "Web performance audit: Core Web Vitals, Lighthouse, TTFB, rendering strategy, HTTP/CDN caching and load optimization. Use when diagnosing frontend speed. Not for compliance (→ web-compliance) or backend load testing."
license: MIT
compatibility: grok-build, claude-code, codex, opencode
allowed-tools: Read, Grep, Glob
disable-model-invocation: false
user-invocable: true
metadata:
  author: "Soluciones-Alexendros"
  domain: "web"
  keywords:
    - web-performance
    - web
    - performance
    - cwv
    - lighthouse
    - caching
    - rendering
  language: "en"
  type: "audit"
  version: "8.1.0"
---

# Web Performance

## Overview

Frontend performance audit: Core Web Vitals (LCP, INP, CLS), server response (TTFB),
rendering strategy (SSR, SSG, ISR, islands, CSR), HTTP and CDN caching, and asset
delivery. Findings are tied to a measured metric, lab or field, and to the resource
that causes it.

## When to Use

- A page is slow to load, janky on interaction or shifts while loading.
- The operator asks for Lighthouse, PageSpeed, Core Web Vitals or a caching review.
- Before shipping a change to rendering mode, images, fonts, third-party scripts or
  cache headers.

Not for: legal, accessibility or SEO compliance (→ web-compliance), backend load or
stress testing, security headers as a security finding (→ web-owasp).

## Thresholds (75th percentile, field data)

| Metric | Good     | Poor     |
| ------ | -------- | -------- |
| LCP    | ≤ 2.5 s  | > 4.0 s  |
| INP    | ≤ 200 ms | > 500 ms |
| CLS    | ≤ 0.1    | > 0.25   |
| TTFB   | ≤ 0.8 s  | > 1.8 s  |

## Procedure

1. **Measure first.** Field data when it exists (CrUX, PageSpeed Insights, RUM with
   `web-vitals` attribution); otherwise lab with Lighthouse 13. Say which one each
   number comes from: lab and field disagree, and only field data decides CWV status.
2. **Find the culprit.** Use the Lighthouse 13 insight audits: `lcp-phases-insight` and
   `lcp-discovery-insight` for LCP, `interaction-to-next-paint-insight` for INP,
   `cls-culprits-insight` for CLS, `document-latency-insight` for TTFB,
   `render-blocking-insight`, `image-delivery-insight`, `use-cache-insight`,
   `third-parties-insight`. Details: [lighthouse-guide.md](references/lighthouse-guide.md),
   [cwv-deep-dive.md](references/cwv-deep-dive.md).
3. **Check delivery.** Cache-Control and CDN behaviour per asset class
   ([caching-strategies.md](references/caching-strategies.md)) and whether the rendering
   mode fits the page ([rendering-modes.md](references/rendering-modes.md)).
4. **Fix and re-measure.** One change at a time, same conditions, before and after.

Spanish working checklist: [performance.md](references/performance.md). Crawl and
indexing checks that affect speed: [seo-tecnico.md](references/seo-tecnico.md).

## Output format

`| # | Metric | Value (lab/field) | Culprit (resource or code) | Fix | Expected gain |`,
then the before/after numbers for anything changed. A metric you could not measure is
`not_run` with the reason (no URL, no browser, no field data).
