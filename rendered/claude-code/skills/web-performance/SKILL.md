---
name: web-performance
description: "Web performance audit: Core Web Vitals (LCP, INP, CLS), Lighthouse 12, TTFB/FCP, rendering (SSR/SSG/ISR/islands), caching HTTP/CDN, load optimization and technical frontend diagnosis. Use when performing performance audit, Lighthouse/CWV, load optimization, stability visual, caching or technical frontend diagnosis. Not for compliance audits (→ web-compliance) nor backend load testing."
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
  version: "8.0.2"
---

# Web Performance

## Overview

Web performance audit: Core Web Vitals (LCP, INP, CLS), Lighthouse 12, TTFB/FCP, rendering
(SSR/SSG/ISR/islands), caching HTTP/CDN, load optimization and technical frontend diagnosis.
Use when performing performance audit, Lighthouse/CWV, load optimization, stability
visual, caching or technical frontend diagnosis.

## When to Use

- When performance audit is requested
- For Lighthouse/CWV
- For load optimization
- For visual stability (CLS)
- For HTTP/CDN caching
- For technical frontend diagnosis

## Not for:

not for compliance audits (→ web-compliance) nor backend load testing. CWV overlaps SEO/accessibility (→ web-compliance).

- Legal compliance or accessibility (→ web-compliance)

## Core Web Vitals

| Metric | Meaning                   | Good Threshold |
| ------ | ------------------------- | -------------- |
| LCP    | Largest Contentful Paint  | < 2.5s         |
| INP    | Interaction to Next Paint | < 200ms        |
| CLS    | Cumulative Layout Shift   | < 0.1          |

## Lighthouse 12

- Generates complete report
- Multiple categories
- Weighted scores

## Caching

- HTTP caching headers
- CDN configuration
- Strategic browser cache
