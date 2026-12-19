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

`mr render` is the native generator. It materializes `.cursor/agents/mr-<profile>.md`
and prepared profile files under `rendered/<surface>/agents/`. `tools/agents/generate.py`
stays as the Cursor byte twin used by `tools/validate/agents.py`.

```bash
mr render                 # write
mr render --check         # drift = exit 1
```

Generated files are committed; edit the YAML, never the Markdown.

Codex has no agent-file layer, so for it this registry is the authoritative
description of the profiles and the renderer emits no Codex agent files. The
loss is recorded in `rendered/manifest.json`.

OpenCode V2 does have subagents. Prepared files live under
`rendered/opencode/agents/`. `mr install --harness opencode` still derives
`.opencode/agents/mr-<profile>.md` from `.cursor/agents` until a later install
phase: `mode: subagent`, and read-only profiles deny `edit` and `shell`.

The agent list in `skills/project-machineroom/references/harnesses.md` is not
updated by this change: M11 (#170) rewrites that reference together with the
native adapters.
