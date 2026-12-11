# Agent profiles

Single source of truth for machineroom agent profiles (M9, issue #168). One YAML
per profile; nothing about a profile lives only in a harness file.

## Profiles

| Profile        | Role         | Write scope                     | Can delegate to                                 |
| -------------- | ------------ | ------------------------------- | ----------------------------------------------- |
| `orchestrator` | orchestrator | none                            | planner, programmer, worker, reviewer, verifier |
| `reviewer`     | reviewer     | none                            | programmer, worker, verifier                    |
| `programmer`   | programmer   | `src/**`, `tests/**`, `docs/**` | reviewer, verifier                              |
| `planner`      | planner      | none                            | programmer, worker, verifier                    |
| `verifier`     | verifier     | none                            | planner, programmer                             |
| `worker`       | worker       | product paths                   | reviewer, verifier                              |

Mandatory fields per profile: `name`, `role`, `description`, `read_scope`,
`write_scope`, `allowed_skills`, `handoffs`, `forbidden`. The generator also
needs `model`, `intro` and `instructions`; `schema_version` pins the format.

Semantic rules enforced by `tools/validate/agents.py`:

- `orchestrator` and `reviewer` never implement: empty `write_scope`, no `role-*`
  skills and `implement` in `forbidden`.
- No implementer (`write_scope` non-empty) may publish or merge: both
  capabilities must stay in `forbidden`.
- `programmer` implements one packet: at least one `role-*` skill and a bounded
  `write_scope` (never `**/*`).
- No profile delegates to itself, and every handoff targets a real role.

## Harness output

Grok Build (Cursor-compatible layout) is the only harness with agent files:

```bash
uv run --project tools python3 tools/agents/generate.py            # write
uv run --project tools python3 tools/agents/generate.py --check    # drift = exit 1
```

It materializes `.cursor/agents/mr-<profile>.md` deterministically and
idempotently. Those files are generated and committed; edit the YAML, never the
Markdown.

Codex CLI and OpenCode receive **skills only** (`.agents/skills/`,
`.opencode/skills/`). Codex has no agent-file layer, so for it this registry is
the authoritative description of the profiles and the generator emits nothing.

OpenCode V2 does have subagents. `mr install --harness opencode` derives
`.opencode/agents/mr-<profile>.md` from the generated `.cursor/agents` files:
`mode: subagent`, and read-only profiles (`orchestrator`, `reviewer`, planner,
verifier) deny `edit` and `shell`. Implementers inherit permissions and stay
bound by the `forbidden` list in the registry.

The agent list in `skills/project-machineroom/references/harnesses.md` is not
updated by this change: M11 (#170) rewrites that reference together with the
native adapters.
