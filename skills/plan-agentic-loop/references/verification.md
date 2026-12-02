# Verification algorithm

External verification runs by the runtime (not the model) every iteration.

## Per-iteration steps
1. Collect state: repo, last commit, dod.md content, prior receipts.
2. Execute mandatory checks (fail-fast or all, record all):
   - Test commands (exit code 0)
   - Linter commands (exit code 0)
   - Metric commands that return a number compared against thresholds in dod.md
   - Explicit criteria commands listed in dod.md
3. Global evaluation:
   - All pass → DoD met → hand off to → project-status (commit / PR / merge) → stop `dod-passed`
   - Any fail → continue loop unless hard limit hit
4. Check hard limits before/after:
   - max_iterations
   - budget (tokens/cost/time)
   - stagnation (repeated same failure or empty useful diff)
5. Write receipt.

## Anti-reward-hacking
- Detect and reject modifications that delete asserts, lower thresholds, skip tests, or rewrite dod.md to weaken criteria.
- Treat such attempts as check failures.

## Explicit stop reasons
- dod-passed
- max-iterations
- budget
- stagnation
- error-irrecuperable
