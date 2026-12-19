---
description: "Markdown report template for Definition of Done assessment. Use when producing the final status and next-plans output."
connections: [dod-criteria]
---

# DoD Assessment Report Template

Use this structure for the final output. Fill every section. Be concrete and actionable.

```markdown
# Definition of Done — Assessment

**Repository**: `<name or path>`
**Date**: YYYY-MM-DD
**Overall Status**: Ready / Near / In Progress / Early
**DoD Score**: X/Y criteria Met

## Executive Summary
[2-4 sentences: current maturity, biggest blockers, estimated effort to Done.]

## Criteria Status

| Category | Criterion | Status | Evidence | Gap |
|----------|-----------|--------|----------|-----|
| Code | ... | Met/Partial/Missing | ... | ... |
| Testing | ... | ... | ... | ... |
| ... | ... | ... | ... | ... |

## What Is Already Done
- Bullet list of solid Met items with evidence.

## Gaps Blocking Done
Prioritized list (P0 = must fix to call Done, P1 = strongly recommended, P2 = nice-to-have).

### P0 — Blocking
1. [Concrete action] — why it blocks

### P1 — High Value
1. ...

### P2 — Polish
1. ...

## Next Plans to Reach Done
Ordered roadmap (design → adapt → execute).

### Immediate (this week)
- [ ] Action 1 (owner / command / expected outcome)
- [ ] Action 2

### Short-term (next 2-4 weeks)
- [ ] ...

### Medium-term
- [ ] ...

## Verification Commands Run
```bash
# List the actual commands executed and their key results
```

## Recommendations
- Adapt DoD criteria for this project type if needed.
- Suggested ownership or automation (CI checks, pre-commit, etc.).
```

Always include the table and the prioritized next plans. Quote real evidence (file paths, command outputs, coverage numbers).