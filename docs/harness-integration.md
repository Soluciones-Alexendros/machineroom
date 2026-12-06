# Harness integration status

Grok Build, Codex CLI and OpenCode (V2) are the supported harnesses. The Arch canary checks client versions, installed links (level A) and native discovery (level B) against a pinned matrix and a latest matrix. Release promotion requires the pinned run. The report records the resolved container digest, installed packages, client versions and both verdicts. The canary uses an isolated home, user-scope links for Grok discovery and a temporary loopback OpenCode server.

Both matrices reuse their verified OpenCode and Grok Build executables to call the bundled `mr-mcp` tool `status` over stdio. The test drives the real clients with a scripted provider in a temporary loopback-only network namespace on the runner. The MCP artifacts record the resulting project phase and revision.

| Harness    | Level | Evidence                                                                          |
| ---------- | ----- | --------------------------------------------------------------------------------- |
| Grok Build | A     | `bash scripts/install.sh --harness grok-build --target <dir>` symlinks each skill |
| Codex CLI  | A     | `bash scripts/install.sh --harness codex --target <dir>` symlinks each skill      |
| OpenCode   | A     | `bash scripts/install.sh --harness opencode --target <dir>` symlinks each skill   |

The installed catalog lives under `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`. `$HOME/.machineroom` remains a compatibility alias for existing harness links. `machineroom-install` materialises the runtime from a verified release.

The pinned canary also boots the official signed Arch cloud image in QEMU to exercise the sandbox with a stock Arch kernel. It installs the static runtime in the guest, checks Landlock, namespaces and effective cgroup limits, and runs the `init` pilot through CLI and MCP as an unprivileged user. It then disables user namespaces inside the guest and checks that both entry points block without creating project state. The `arch-sandbox` artifact contains the serial log and SHA-256 digests of the image and the bubblewrap package.

Run the same check locally with QEMU, OVMF, bsdtar and GnuPG installed.

```bash
target=x86_64-unknown-linux-musl
cargo build --locked --release --manifest-path runtime/Cargo.toml --target "$target"
bash scripts/tests/test_arch_sandbox_vm.sh \
  "runtime/target/$target/release/mr" "runtime/target/$target/release/mr-mcp" /tmp/mr-arch-sandbox
```

## Level A

- Symlinks are absolute in project scope and relative in user scope, and resolve to `$HOME/.machineroom/skills/<name>`.
- `--target` does not write `$HOME`. `--user` is the only path that writes the user skills directory.
- Dry-run creates neither the destination nor the manifest.
- `scripts/tests/test_install.sh` and `scripts/tests/test_execution_e2e.sh` cover the gate. The lifecycle is `runtime-install` → `harness-install` → `diagnose` → `repair` → `verify`.
- `doctor.py --harness grok-build|codex|opencode` verifies level A links; `machineroom-install verify` is the post-install gate with exit 0 only on pass.

## Codex contract surfaces

- Project skills use `<project>/.agents/skills`. User skills use `~/.agents/skills`.
- Reinstall moves links owned by Machineroom from the corresponding `.codex/skills`. A conflicting legacy entry without installer ownership aborts the migration.
- Level A accepts legacy-only installations and flags catalog IDs present in both locations. `doctor.py --harness codex --native` also asks Codex App Server to list the enabled skills for the project.

## OpenCode contract surfaces

- Project skills: `<project>/.opencode/skills/<name>/SKILL.md` (absolute links).
- User skills: `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/skills/<name>/SKILL.md` (relative links from a verified `$HOME/.machineroom` runtime).
- `scripts/install.sh --harness opencode` is the AI wrapper; `--components full` is rejected because OpenCode has no versioned hooks/rules/agents in this repository.
- `uv run --project tools python3 tools/harness/doctor.py --harness opencode --json` verifies level A links plus `opencode-source-collision`. An explicit `skills` entry in `opencode.json` wins by precedence, so a second catalog with the same ids is a `fail`, never a silent shadow.
- OpenCode V2 ignores frontmatter `compatibility` and `allowed-tools`; it derives skill ids from paths. `disable-model-invocation: true` behaves as `opencode/autoinvoke: false` and is kept on host-mutating skills.
- Level B is opt-in via `MR_OPENCODE_NATIVE_OPT_IN=1` and requires an OpenCode V2 binary. The check sends `location[directory]` to `opencode api get /api/skill` and requires all 18 catalog IDs. `MR_OPENCODE_NATIVE_SERVER` optionally selects an explicit server for an isolated test. Level A verifies link provenance. A missing binary or opt-in gives `not_run` (exit 3), and a V1 binary gives `blocked`.
- Level C (permissions) is out of scope: loading a skill does not authorize Bash, network, secrets or paths outside the project. No permission widening is installed.

## Grok Build contract surfaces

Versioned under `.cursor/` (Cursor-compatible layout; skills symlinks are **not** committed; run `install.sh --harness grok-build`):

- `.cursor/rules/machineroom.mdc` (`alwaysApply: true`)
- `.cursor/hooks.json`, `.cursor/hooks/session_start.py`, `.cursor/hooks/shell_gate.py`
- `.cursor/agents/mr-verifier.md`
- `tools/validate/tests/test_shell_gate.py`

Surfaces are scope-aware under `--user`: the catalog is `$HOME/.machineroom`, and every owned path under `~/.cursor` is a relative symlink into that runtime. The project rule is omitted because Cursor-compatible user rules live in Settings. Hook commands are materialised with absolute runtime paths, so one `hooks.json` serves project and user scope without mutating the runtime. `doctor.py --full` accepts both scopes.

Levels beyond A:

- **B (native discovery/load):** `grok inspect` lists all 18 catalog skills. `grok_discovery_check` reports `not_run` when the binary is missing.
- **C (shell gate):** host-mutating shell (e.g. `apt-get upgrade`) is `deny` or `ask` through `beforeShellExecution`; ordinary commands stay open. Human verification only → **`not_run` in CI**.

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
`run_id`. It verifies the active plan, Git base, completion receipt and confined patch
bytes and reports `authorized: false`. Use `mr plan-operation OPERATION` to inspect host
or publication requirements without accessing project files or requesting credentials.
It returns exit code 3 while no native executor can enforce the reported policy.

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
