# Harness integration status

Grok Build, Codex CLI, OpenCode (V2) and Claude Code are the supported harnesses. The Arch canary checks client versions, installed packages and manifests (level A) and native discovery (level B) against a pinned matrix and a latest matrix. Release promotion requires the pinned run. The report records the resolved container digest, installed packages, client versions and both verdicts. The canary uses an isolated home, user-scope package installs for Grok discovery and a temporary loopback OpenCode server.

Both matrices reuse their verified OpenCode and Grok Build executables to call the bundled `mr-mcp` tool `status` over stdio. The test drives the real clients with a scripted provider in a temporary loopback-only network namespace on the runner. The MCP artifacts record the resulting project phase and revision.

| Harness     | Level | Evidence                                                                               |
| ----------- | ----- | -------------------------------------------------------------------------------------- |
| Grok Build  | A     | `mr install --harness grok-build --repo <dir>` materializes packages + full components |
| Codex CLI   | A     | `mr install --harness codex --repo <dir>` materializes skill packages                  |
| OpenCode    | A     | `mr install --harness opencode --repo <dir>` materializes skill packages               |
| Claude Code | A     | `mr install --harness claude-code --repo <dir>` materializes packages, MCP and hooks   |

The installed catalog lives under `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`. `$HOME/.machineroom` remains a compatibility alias for existing installations. `mr install` materializes the runtime from a verified release and `runtime/src/harness/` materializes the harness packages.

The pinned canary also boots the official signed Arch cloud image in QEMU to exercise the sandbox with a stock Arch kernel. It installs the static runtime in the guest, checks Landlock, namespaces and effective cgroup limits, and runs the `init` pilot through CLI and MCP as an unprivileged user. It then disables user namespaces inside the guest and checks that both entry points block without creating project state. The `arch-sandbox` artifact contains the serial log and SHA-256 digests of the image and the bubblewrap package.

Run the same check locally with QEMU, OVMF, bsdtar and GnuPG installed.

```bash
target=x86_64-unknown-linux-musl
cargo build --locked --release --manifest-path runtime/Cargo.toml --target "$target"
bash scripts/tests/test_arch_sandbox_vm.sh \
  "runtime/target/$target/release/mr" "runtime/target/$target/release/mr-mcp" /tmp/mr-arch-sandbox
```

## Level A

- Each installed skill is a real directory with `SKILL.md`, its subtrees and `.machineroom-skill.json` (digest + per-file `sha256`/`mode`). The harness root records `.machineroom-install.json`.
- `--repo`/`--target` do not write `$HOME`. `--user` is the only path that writes the user skills directory.
- Dry-run creates neither the destination nor the manifest.
- `scripts/tests/test_install.sh`, `scripts/tests/test_install_journal_wa.sh` and `runtime/tests/harness_install.rs` cover the gate. The lifecycle is `mr install` → `mr doctor` → `mr repair` → `mr verify`.
- `mr doctor --harness grok-build|codex|opencode|claude-code` verifies level A manifests and package digests; `mr install --verify` is the post-install gate with exit 0 only on pass. Legacy symlink installs remain diagnosable. Claude Code also fails level A when a recorded MCP or hook merge no longer matches the foreign settings digest.

## Codex contract surfaces

- Project skills use `<project>/.agents/skills`. User skills use `~/.agents/skills`.
- Reinstall migrates links owned by Machineroom from the corresponding `.codex/skills` and materializes the package under `.agents/skills`. A conflicting legacy entry without installer ownership aborts the migration.
- Level A accepts legacy-only installations and flags catalog IDs present in both locations. `mr doctor --harness codex --native` also asks Codex App Server to list the enabled skills for the project.

## OpenCode contract surfaces

- Project skills: `<project>/.opencode/skills/<name>/SKILL.md` (materialized package).
- User skills: `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/skills/<name>/SKILL.md` (materialized package from the verified runtime).
- `mr install --harness opencode` is the canonical path; `--components full` is rejected because OpenCode has no versioned hooks/rules/agents in this repository.
- `mr doctor --harness opencode --target DIR --json` verifies the install manifest, package digests and `opencode-source-collision`. An explicit `skills` entry in `opencode.json` wins by precedence, so a second catalog with the same ids is a `fail`, never a silent shadow.
- OpenCode V2 ignores frontmatter `compatibility` and `allowed-tools`; it derives skill ids from paths. `disable-model-invocation: true` behaves as `opencode/autoinvoke: false` and is kept on host-mutating skills.
- Level B is opt-in via `MR_OPENCODE_NATIVE_OPT_IN=1` and requires an OpenCode V2 binary. The check sends `location[directory]` to `opencode api get /api/skill` and requires all 18 catalog IDs. `MR_OPENCODE_NATIVE_SERVER` optionally selects an explicit server for an isolated test. Level A verifies link provenance. A missing binary or opt-in gives `not_run` (exit 3), and a V1 binary gives `blocked`.
- Level C (permissions) is out of scope: loading a skill does not authorize Bash, network, secrets or paths outside the project. No permission widening is installed.

## Grok Build contract surfaces

Versioned under `.cursor/` (Cursor-compatible layout; installed skills are **not** committed; run `mr install --harness grok-build`):

- `.cursor/rules/machineroom.mdc` (`alwaysApply: true`; generated from `docs/contracts/execution-contract.md`)
- `.cursor/hooks.json` (`mr hook session-start|route-context|shell-gate --protocol cursor`)
- `.cursor/agents/mr-verifier.md`
- `tools/validate/tests/test_shell_gate.py`

Surfaces are scope-aware under `--user`: the catalog is `$HOME/.machineroom`, and every owned path under `~/.cursor` is a materialized package or generated component recorded in the manifest. The project rule is omitted because Cursor-compatible user rules live in Settings. Hook commands are materialised with absolute runtime paths, so one `hooks.json` serves project and user scope without mutating the runtime. `mr doctor --full` accepts both scopes.

Levels beyond A:

- **B (native discovery/load):** `grok inspect` lists all 18 catalog skills. `mr doctor --native` reports `not_run` when the binary is missing.
- **C (shell gate):** host-mutating shell (e.g. `apt-get upgrade`) is `deny` or `ask` through `beforeShellExecution`; ordinary commands stay open. Human verification only → **`not_run` in CI**.

## Claude Code contract surfaces

- Project packages live under `<repo>/.claude`. User packages live under `~/.claude`. `--repo` does not write `$HOME`.
- `--components full` (the default) merges `mcpServers.machineroom` and the hooks `session-start`, `route-context` and `shell-gate` with `--protocol claude`. The hook command is `{runtime}/bin/mr`.
- `mr doctor --harness claude-code` checks manifests and digests (A), recorded foreign settings, and the installed shell gate (C): `git status` stays allow, `apt-get upgrade` is deny, and a network command is ask.
- Level B is `--native`. If `claude` is on `PATH`, doctor runs `claude --init-only` and requires the debug log to load `<target>/.claude/skills` with at least the catalog skill count. A missing binary is `not_run` with that reason, never a pass.
- From a Claude install, `mr run` and `mr-mcp` keep the same blocked contract as the other harnesses. A real Claude client smoke stays `not_run` when the binary is absent; the runtime contract tests still run.
- The blocking CI coverage is the `claude-install` step of `e2e-install-matrix` (`ubuntu-native`).

## Permissions

Loading a skill does not authorize Bash, network, secrets, or paths outside the project, in any harness. Product restrictions (`DenyProvider`, `run_registered`, evidence binding) remain even when the harness can load the skill file. OpenCode V2 permission rules in `opencode.json` are operator-owned and are never written by these installers.

## Execution API (product)

- Callers use `run_registered(operation_id, params)` only. Free-form `run_operation(..., argv=..., effect=...)` is rejected.
- Evidence uses content digests (SHA-256 of bytes), UUID `run_id`, and phase/skill/target binding before `--complete`.
- Status advances under a full read→validate→write lock with idempotent replay of the same `run_id`.

The `workspace-artifact` profile accepts a single filename and UTF-8 content up to 64 KiB.
It publishes a new file without replacing an existing entry. Artifact publication leaves the
independent phase-completion checks in place. The registry declares the operations available to
the native runner. `mr-mcp --allow-workspace` enables artifact publication for the configured
project. `--allow-init` continues to enable initialization separately.

| Operation                  | Destination under `.machineroom/` |
| -------------------------- | --------------------------------- |
| `schema_write`             | `schemas/NAME.json`               |
| `status_board`             | `status-boards/NAME.md`           |
| `specify`                  | `specifications/NAME.md`          |
| `plan`, `plan_self_change` | `plans/NAME.md`                   |
| `tasks`                    | `tasks/NAME.md`                   |

```bash
printf '%s\n' '{"name":"example.json","content":"{\"type\":\"object\"}"}' \
  | mr run schema_write --repo "$PWD" --params -
```

The `workspace-toolchain` profile runs fixed Make targets on a disposable snapshot of
tracked regular files. It excludes Git metadata, runtime state and recognized credential
files. The build receives a private home and temp directory, a read-only system toolchain,
no inherited environment and no network sockets. The limits are 64 tasks, 512 MiB, 100%
of one CPU and 120 seconds. Use a project with an offline toolchain and the matching target.
These operations are available on the CLI, through the Rust bridge in Python, and on
MCP when the operator starts `mr-mcp --allow-toolchain` for the configured project.

| Operation       | Targets                            | Result                                                                                                                                                                                                           |
| --------------- | ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `local_gates`   | `make validate`                    | A successful process result                                                                                                                                                                                      |
| `red_green`     | `make test-red`, `make test-green` | Fresh `dist/test-red.json` and `dist/test-green.json` reports with `cases`, `failures` and `errors`; both must report cases, the red report must show test failures and the green report must show zero failures |
| `sbom_generate` | `make sbom`                        | A validated CycloneDX JSON document from `dist/sbom.cdx.json`                                                                                                                                                    |
| `package`       | `make package`                     | A validated archive of regular files from `dist/package.tar.gz`                                                                                                                                                  |

A separate sandbox publishes each successful SBOM or package by SHA-256 under
`.machineroom/build/OPERATION/`. The build itself sees only the disposable snapshot.
To exercise the four recipes and MCP on a host with a working sandbox, run
`bash scripts/tests/test_toolchain_scope.sh /path/to/bin/mr` with `mr-mcp` next to `mr`.

`mr review OPERATION --repo DIR --params -` accepts a JSON request with `task_id` and
`run_id` for reviewed workspace changes, or only `run_id` for native operator evidence.
It verifies the active plan, Git base, completion receipt and confined patch bytes and
reports `authorized: false`. Use `mr plan-operation OPERATION` to inspect host or
publication requirements without accessing project files or requesting credentials. It
returns exit code 3 because execution still needs an approval bound to the reported
`plan_digest`; `mr run OPERATION --repo DIR` executes the approved native host handler
(`create_snapshot`, `validate_snapshot`, `clean_userspace_caches`, `clean_temp`,
`hygiene`, `publish`) when `MR_OPERATOR_APPROVAL` carries the HMAC of that digest under the operator key (see [host-operations](host-operations.md)). Operations without
a native handler stay blocked with an explicit reason.

## Python harness shims

`tools/harness/installer_cli.py` was removed together with its last consumer: the
`ubuntu-native` leg of `e2e-install-matrix` now takes `mr`/`mr-mcp` from
`runtime-build`, writes the release inventory and installs the runtime natively before exercising the shell installers. No Python
remains on the installation path.

## MCP servers (canonical list)

Secrets never live in this repository. Every entry that needs a token, header or
OAuth session is declared in the **user** files (`~/.codex/mcp.json`, `~/.grok/.mcp.json`,
`~/.cursor/mcp.json`), never in `.codex/mcp.json` or `.cursor/mcp.json` committed
here. `.codex/mcp.json` is optional and may only declare servers with no secret.

| Server            | Secrets         | Harness exposure | Purpose                                                |
| ----------------- | --------------- | ---------------- | ------------------------------------------------------ |
| `github`          | `gh auth token` | `deferred`       | Repos, PRs, issues, Actions logs, secret scanning      |
| `context7`        | none            | `codemode`       | Up-to-date library/framework docs                      |
| `playwright`      | none            | `codemode`       | Browser driving: a11y snapshot, clicks, screenshots    |
| `chrome-devtools` | none            | `codemode`       | Performance traces, Core Web Vitals, network waterfall |
| `notion`          | OAuth           | `deferred`       | Workspace search, pages, databases, comments           |

Rules:

- Exposure is `codemode` by default so tools are reached from scripts; `deferred`
  keeps large servers behind `tool_search`. Set `toolExposure` per tool to make a
  few direct and to hide destructive ones (`delete_file`, `fork_repository`, ...).
- Grok Build reads `~/.grok/.mcp.json` and Cursor-compatible `~/.cursor/mcp.json`; Codex reads `~/.codex/mcp.json` (user) and `.codex/mcp.json` (project, trusted only); OpenCode reads its own `opencode.json` MCP block. Aligning each client is a host step: it is not part of this repository's diff.
- Documenting a server here does not authorize it. Network access still needs
  the operator's approval through the execution layer.
- Check operator-configured servers locally with `grok mcp list` (Grok Build),
  `codex mcp list` (Codex) or the OpenCode client.
