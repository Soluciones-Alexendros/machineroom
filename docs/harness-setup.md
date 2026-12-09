# Harness setup — Grok Build, Codex CLI and OpenCode CLI

`skills/` is the only committed catalog. The installer creates symlinks from a
single machine runtime at `$HOME/.machineroom`; it never copies skill bodies.

Supported harnesses: `grok-build`, `codex`, `opencode`. Pi is not supported.

## Runtime (`~/.machineroom`)

The home runtime is a verified release downloaded from GitHub. The development
checkout stays in the working tree and is never copied there.

```bash
./machineroom-install runtime-install --version 10.0.0
./machineroom-install runtime-update --latest
./machineroom-install status
```

`runtime-install` verifies `SHA256SUMS` and the GitHub attestation, extracts with
zip-slip/size gates, then swaps the runtime atomically with backup and rollback.
The runtime records `release:<version>`, a payload digest and the absolute hook
commands used by every harness. It only accepts a release-shaped tree (no
`.git`) whose `package.json` matches the requested version.

`runtime-update` resolves the latest stable SemVer tag unless `--version` is
given. `--dry-run` prints the planned version/digest without writing.

## Harness install

```bash
# Project scope
./machineroom-install harness-install --harness grok-build --repo ~/Work/app
./machineroom-install harness-install --harness codex --repo ~/Work/app
./machineroom-install harness-install --harness opencode --repo ~/Work/app

# User scope
./machineroom-install harness-install --harness grok-build --user
./machineroom-install harness-install --harness codex --user
./machineroom-install harness-install --harness opencode --user
```

`scripts/install.sh` is the compatibility dispatcher and accepts the same
harnesses. `cursor` is an alias of `grok-build`; `pi` is rejected.

| Harness    | Project target     | User target                                  | Components                   |
| ---------- | ------------------ | -------------------------------------------- | ---------------------------- |
| Grok Build | `<repo>/.cursor`   | `~/.cursor`                                  | skills, agents, hooks, rules |
| Codex CLI  | `<repo>/.agents`   | `~/.agents`                                  | skills                       |
| OpenCode   | `<repo>/.opencode` | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills                       |

### Committed vs generated

`skills/` is the **only committed catalog**. Everything a harness consumes is either
committed shared source or materialized by the installer:

| Path                                 | Committed in repo    | Generated on install                                  |
| ------------------------------------ | -------------------- | ----------------------------------------------------- |
| `skills/`                            | Yes (single source)  | Copied into `~/.machineroom/skills` (release payload) |
| `.cursor/agents/`                    | Yes                  | Linked into `<repo>/.cursor/agents` or `~/.cursor`    |
| `.cursor/hooks/`, `.cursor/rules/`   | Yes                  | Linked; hook commands point at the runtime            |
| `.cursor/skills/`                    | No (only `.gitkeep`) | Linked per skill                                      |
| `.agents/skills/` (Codex)            | No                   | Linked per skill (project or user)                    |
| `.opencode/skills/` (OpenCode)       | No                   | Linked per skill (project or user)                    |
| `.machineroom-install-manifest.json` | No (`.gitignore`)    | Written per install for repair/uninstall              |

There is no Codex/OpenCode manifest equivalent to `.cursor-plugin/`; those clients
discover skills from their conventional directory, so the manifest would add no
information. Grok Build keeps the Cursor-compatible plugin manifest because that is
what `grok inspect` reads.

Grok Build uses the Cursor-compatible layout that `grok inspect` discovers:
`.cursor/skills`, `.cursor/agents`, `.cursor/hooks` and `.cursor/rules`. Hook
commands are absolute paths into the runtime, so project and user scope share
one `hooks.json` and the runtime is never rewritten by a harness install.

Project links are absolute into the runtime. User links are relative. Every
install writes `.machineroom-install-manifest.json` (skills harnesses) or
`.machineroom-full-manifest.json` (Grok Build) and a write-ahead journal used
for rollback. Foreign files, directories and symlinks are refused, never
overwritten.

## Lifecycle

```bash
./machineroom-install diagnose --repo ~/Work/app --json
./machineroom-install repair --harness grok-build --repo ~/Work/app
./machineroom-install verify --repo ~/Work/app
```

- `diagnose` compares the runtime version with the latest GitHub release,
  recomputes the payload digest, and reports missing/broken/foreign harness
  links. Exit 0 means no deviations; 1 means degraded.
- `repair` reinstalls the runtime (latest or `--version`) and relinks the
  selected harness, or all harnesses when `--harness` is omitted.
- `verify` is the post-install gate: runtime payload + digest + every installed
  harness link. Exit 0 only on pass.

All commands accept `--json` and return structured failures
`FAIL <component> <function>: <detail>`, plus a `failures` array in JSON.

## Uninstall

```bash
./machineroom-install harness-uninstall --harness codex --repo ~/Work/app
./machineroom-install harness-uninstall --harness grok-build --user
```

Uninstall removes only resources recorded in the manifest and still resolving
under the runtime. Foreign or replaced resources are retained.

## Legacy installers

`scripts/install-cursor.sh` and `scripts/install-opencode.sh` remain for flat
skill destinations and development checkouts. They share
`scripts/lib/link-skills.sh` and do not create the runtime. For anything that
should persist across releases, use `machineroom-install` (project or user
scope).
