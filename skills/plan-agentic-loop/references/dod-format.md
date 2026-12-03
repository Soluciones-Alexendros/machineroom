# Expected dod.md format

A simple markdown or structured file that the runtime can parse.

## Minimal example
```markdown
# Definition of Done

## Tests
- command: npm test
  expect: exit 0

## Linters
- command: npm run lint
  expect: exit 0

## Metrics
- command: npm run coverage
  metric: coverage
  threshold: >= 80

## Explicit criteria
- command: test -f dist/index.js
  expect: exit 0
- command: grep -q "feature-x" src/main.ts
  expect: exit 0
```

## Rules
- Every check must be executable as a shell command that returns an exit code.
- Metrics must produce a parseable number.
- The agent must not rewrite this file to weaken criteria.
