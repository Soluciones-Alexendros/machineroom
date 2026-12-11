# Harness setup — Grok Build, Codex CLI and OpenCode CLI

`skills/` is the only committed catalog. The native adapters in
`runtime/src/harness/` build **versioned skill packages** (M10) from the active
runtime and materialize them as real directories in each harness. No symlink
points at the checkout, and installation no longer needs `python3` or `uv`
(#179 closed by M11).

Supported harnesses: `grok-build`, `codex`, `opencode`. Pi is not supported.

## Runtime (`~/.machineroom`)

The home runtime is a verified release downloaded from GitHub. The development
checkout stays in the working tree and is never copied there.

```bash
mr install --version 10.1.7
mr update --check
mr update
mr status
```

`mr install` verifies `SHA256SUMS`, the GitHub attestation and the
`machineroom.lock` inventory, extracts with zip-slip/size gates, then swaps the
runtime atomically with backup and rollback. The runtime records
`release:<version>`, a payload digest and the absolute hook commands used by
every harness. It only accepts a release-shaped tree (no `.git`) whose
`package.json` matches the requested version.

## Harness install

```bash
# Project scope
mr install --harness grok-build --repo ~/Work/app
mr install --harness codex --repo ~/Work/app
mr install --harness opencode --repo ~/Work/app

# User scope
mr install --harness grok-build --user
mr install --harness codex --user
mr install --harness opencode --user

# Dry-run and post-install verification
mr install --harness codex --repo ~/Work/app --dry-run
mr install --harness codex --repo ~/Work/app --verify
```

`--components full` is the default for `grok-build` and is rejected for the
other harnesses. `--dry-run` performs every preflight and writes nothing.

| Harness    | Project target     | User target                                  | Components                                                     |
| ---------- | ------------------ | -------------------------------------------- | -------------------------------------------------------------- |
| Grok Build | `<repo>/.cursor`   | `~/.cursor`                                  | skills, agents, hooks, rules (`--user` omits the project rule) |
| Codex CLI  | `<repo>/.agents`   | `~/.agents`                                  | skills                                                         |
| OpenCode   | `<repo>/.opencode` | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode` | skills, agents                                                 |

`--components full` materializes the complete Grok Build surface in both scopes; Codex
and OpenCode reject it because only Grok Build ships hooks and rules. Every install —
project or user — writes `<target>/.machineroom-install.json` plus one
`.machineroom-skill.json` per skill, and `mr doctor --harness all` recomputes every
package digest from that manifest. No install creates a symlink to the checkout.

OpenCode additionally receives the agent profiles as `.opencode/agents/mr-<profile>.md`,
derived from the same generated `.cursor/agents` files that ship in the payload.
Read-only profiles deny `edit` and `shell`; the files are recorded in the manifest and
verified like any other component. Codex has no agent surface and receives none.

Codex also recognises the legacy `~/.codex/skills` and `<repo>/.codex/skills`
locations: an install migrates links recorded by a previous Machineroom
manifest, and a foreign entry aborts before writing.

## Installed format

Every install materializes directories and records what it owns:

| Path                                             | Content                                                      |
| ------------------------------------------------ | ------------------------------------------------------------ |
| `<target>/skills/<name>/`                        | `SKILL.md`, `references/`, `scripts/`, `evals/`              |
| `<target>/skills/<name>/.machineroom-skill.json` | name, version, package digest and per-file `sha256`/`mode`   |
| `<target>/.machineroom-install.json`             | harness, scope, source version, skill digests and full files |
| `<target>/.machineroom-install-journal.json`     | write-ahead journal; removed after a successful install      |

`mr doctor` validates the install manifest and every per-file digest. A
tampered or missing package file is a level A failure. `mr repair` re-materializes
a drifted harness from the installed runtime. `mr uninstall` removes only recorded
resources whose digest still matches; modified skills, foreign skills and user
configuration are retained.

Legacy installations based on symlinks have no new manifest. The doctor keeps
diagnosing them with the historical link check (they still report `pass`) and
`mr uninstall` removes only links that resolve into the recorded runtime.

## Grok Build full components

Project scope materializes `agents/`, `hooks/`, `rules/machineroom.mdc` and
`hooks.json` under `<repo>/.cursor`. User scope omits the project rule
(Cursor-compatible clients keep user rules in Customize → Rules) and rewrites
hook commands to absolute runtime paths. Both scopes include the same manifest
and digests, so `mr doctor --full --harness grok-build` verifies the complete
component set.

## Lifecycle

```bash
mr doctor --harness all --target ~/Work/app --json
mr repair --harness grok-build --repo ~/Work/app
mr verify --repo ~/Work/app
```

- `doctor` compares the runtime version with the latest GitHub release,
  recomputes the payload digest and validates every installed manifest and
  package digest. Exit 0 means no deviations; 1 means failure.
- `repair` restores missing/corrupt runtime files from a verified `--source`
  and re-materializes a drifted harness from the installed runtime. `--dry-run`
  plans without writing.
- `verify` is the post-install gate.

All commands accept `--json`.

## Bootstrap

`scripts/bootstrap.sh` is a deprecated shim. It downloads and verifies the
release, installs the runtime with `mr install`, then materializes the harness
with `mr install --harness … --verify`. Only `gh`, `tar`, `sha256sum` and
`realpath` are required; Python and `uv` are not (#179).

## Legacy installers

`scripts/install.sh`, `scripts/install-cursor.sh` and
`scripts/install-opencode.sh` are deprecated shims that delegate on
`mr install --harness …`. `cursor` is an alias of `grok-build`; `pi` is
rejected. They warn on stderr and exit 2 with `MR_SHIM_STRICT=1`.

`tools/harness/installer_cli.py` survives only as the `runtime-install` shim
consumed by `distro-smoke`, which runs from a source checkout without a Rust
binary. It has no harness installation logic, and its removal stays **blocked**
until that workflow builds or downloads `mr`; it is tracked in
[#171](https://github.com/Soluciones-Alexendros/machineroom/issues/171).

## Verification matrix

| Scope         | Harness    | Command                                                        | Manifest                                                               | Gate                                                     |
| ------------- | ---------- | -------------------------------------------------------------- | ---------------------------------------------------------------------- | -------------------------------------------------------- |
| Project, full | Grok Build | `mr install --harness grok-build --components full --repo DIR` | `DIR/.cursor/.machineroom-install.json`                                | `mr doctor --harness grok-build --full --target DIR`     |
| User, full    | Grok Build | `mr install --harness grok-build --components full --user`     | `~/.cursor/.machineroom-install.json`                                  | `mr doctor --harness grok-build --full --target "$HOME"` |
| Project       | Codex CLI  | `mr install --harness codex --repo DIR`                        | `DIR/.agents/.machineroom-install.json`                                | `mr doctor --harness codex --target DIR`                 |
| User          | Codex CLI  | `mr install --harness codex --user`                            | `~/.agents/.machineroom-install.json`                                  | `mr doctor --harness codex --target "$HOME"`             |
| Project       | OpenCode   | `mr install --harness opencode --repo DIR`                     | `DIR/.opencode/.machineroom-install.json`                              | `mr doctor --harness opencode --target DIR`              |
| User          | OpenCode   | `mr install --harness opencode --user`                         | `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/.machineroom-install.json` | `mr install --harness opencode --user --verify`          |

`mr install --verify` fails (exit 1) on any digest mismatch and `mr doctor
--harness all --json` is the read-only gate over the project target. The
doctor resolves project layouts (`.cursor`, `.agents`, `.opencode`), so the
OpenCode user scope is gated by `--verify` at install time; the manifest and
package digests are the same in both cases. Legacy symlink installations have
no new manifest: the doctor keeps diagnosing them with the historical link
check and `mr uninstall` removes only links that resolve into the recorded
runtime.
