# Harness setup — Cursor, OpenCode and Pi

`skills/` is the only catalog that is committed. Installers create symlinks; they do not copy skill bodies.

### OpenCode

You need OpenCode **V2** (V1 uses a different config format and is not supported). From a checkout:

```bash
git clone --depth 1 https://github.com/Soluciones-Alexendros/machineroom.git
cd machineroom
bash scripts/install-opencode.sh --target .opencode/skills   # project
bash scripts/install-opencode.sh --user                     # global
```

Global scope writes to `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/skills` and needs the verified `~/.machineroom` runtime (next section). If `opencode.json` already registers a catalog with the same skill ids via `skills`, the installer refuses: remove that entry first.

Start a new OpenCode session (or reload) after installing or updating user skills. Native B verification is opt-in with `MR_OPENCODE_NATIVE_OPT_IN=1`; see `docs/harness-integration.md`.

## Machine runtime (`~/.machineroom`)

User-scope installs (`--user`) never link into a development checkout. They read a real directory at `$HOME/.machineroom` (not a symlink). That directory is a verified release downloaded from the repository. The development checkout stays in the working tree and is not copied there.

```bash
bash scripts/runtime-sync.sh install --version 8.0.1
```

`sync` refuses to fill `$HOME/.machineroom`. The installed copy records `release:<version>` and rewrites user hooks to `python3 hooks/...`. The version must be a published release; it is not the unpublished working tree.

Then install Cursor, OpenCode and Pi user links (relative paths into the runtime):

```bash
bash scripts/install.sh --harness cursor --components full --user --yes --json
bash scripts/install-opencode.sh --user --yes --json
bash scripts/install-pi.sh --user --yes --json
```

| Default path                                               | Link kind                                                |
| ---------------------------------------------------------- | -------------------------------------------------------- |
| `~/.cursor/skills/<name>`                                  | directory symlink → `../../.machineroom/skills/<name>`   |
| `~/.cursor/agents/*.md`                                    | file symlink                                             |
| `~/.cursor/hooks/*.py`                                     | file symlink                                             |
| `~/.cursor/hooks.json`                                     | file symlink (runtime holds user-scoped commands)        |
| `${XDG_CONFIG_HOME:-$HOME/.config}/opencode/skills/<name>` | directory symlink                                        |
| `~/.pi/agent/skills/<name>`                                | directory symlink                                        |
| `~/.pi/agent/extensions/machineroom.ts`                    | file symlink → runtime `extensions/machineroom/index.ts` |

Project installs (`--target`, checkout `.cursor/skills`) keep absolute symlinks into the checkout that runs the installer. That is the CI/fixture contract.

On failure, install and sync print `FAIL <component> <function>: <detail>` on stderr. With `--json`, the object also includes `failures` (each entry has `component`, `function`, `detail`) so an update can name the exact skill, hook or extension that broke.

## Pi native Git package (release installation)

Install an immutable release as one Pi package; no symlink installer is needed:

```bash
pi install git:github.com/Soluciones-Alexendros/machineroom@v7.1.1
```

Use `--local` for a project-local declaration, subject to Pi project trust. `pi list` shows the configured package. Updating requires selecting a new tag explicitly; a pinned ref does not move on `pi update`. npm distribution is not part of this release channel.

The symlink installers below remain the development flow for a local checkout.

## Public API (flat destinations)

| Destination                               | Command                                                      |
| ----------------------------------------- | ------------------------------------------------------------ |
| Project `.cursor/skills` (default)        | `bash scripts/install-cursor.sh`                             |
| Project `.cursor/skills` via `--target .` | `bash scripts/install-cursor.sh --target .`                  |
| Project `.cursor/skills` explicit         | `bash scripts/install-cursor.sh --target .cursor/skills`     |
| User `~/.cursor/skills`                   | `bash scripts/install-cursor.sh --user`                      |
| Project `.opencode/skills`                | `bash scripts/install-opencode.sh --target .opencode/skills` |
| User OpenCode skills                      | `bash scripts/install-opencode.sh --user`                    |
| Any directory (flat 14 symlinks)          | `bash scripts/install-cursor.sh --target /tmp/test-cursor`   |
| Project `.pi/skills` (default)            | `bash scripts/install-pi.sh`                                 |
| Project `.pi/skills` via `--target .`     | `bash scripts/install-pi.sh --target .`                      |
| User `~/.pi/agent/skills`                 | `bash scripts/install-pi.sh --user`                          |
| Any directory (flat 14 symlinks)          | `bash scripts/install-pi.sh --target /tmp/test-pi`           |

`--target .` (or the checkout root) resolves to the harness default skills directory — it does **not** place symlinks in the repository root. Arbitrary `--target DIR` stays flat (compat 7.0.0).

`--target` never writes `$HOME`. `--dry-run` performs no filesystem writes. `--uninstall` removes only symlinks recorded in the manifest and still owned by this checkout. `--yes` is non-interactive (foreign/real-dir conflicts still refuse). `--json` prints a single JSON object on stdout.

## AI wrapper (`install.sh --harness`)

| Destination                         | Command                                                                             |
| ----------------------------------- | ----------------------------------------------------------------------------------- |
| `/tmp/ai-cursor/.cursor/skills`     | `bash scripts/install.sh --harness cursor --target /tmp/ai-cursor --yes --json`     |
| `/tmp/ai-pi/.pi/skills`             | `bash scripts/install.sh --harness pi --target /tmp/ai-pi --yes --json`             |
| `/tmp/ai-opencode/.opencode/skills` | `bash scripts/install.sh --harness opencode --target /tmp/ai-opencode --yes --json` |
| User cursor/opencode/pi skills      | `bash scripts/install.sh --harness cursor\|opencode\|pi --user --yes`               |

The wrapper nests under `.cursor/skills`, `.opencode/skills` or `.pi/skills` unless the path already ends in a skills directory. `.` and any other relative `--target` anchor to this checkout, not the current working directory. `--user` overrides `--target` and warns on stderr. Public `install-cursor.sh --target /tmp/test-cursor` remains flat.

### Cursor component modes

The default `--components skills` is explicitly a partial installation. To install skills, rules, agents and hooks transactionally into a project root:

```bash
bash scripts/install.sh --harness cursor --components full --target /tmp/ai-cursor --yes --json
```

A full target is the project root, not its skills directory. Full dry-run writes nothing; uninstall uses the full manifest and retains foreign or changed resources. The Cursor plugin remains the native distribution for the complete harness.

`--user --components full` targets `~/.cursor` and is scope-aware, because Cursor reads different surfaces per scope:

| Component               | Project scope `<project>/.cursor` | User scope `~/.cursor` (from `~/.machineroom`)                   |
| ----------------------- | --------------------------------- | ---------------------------------------------------------------- |
| `skills/*`              | absolute symlink                  | relative directory symlink                                       |
| `agents/*.md`           | absolute symlink                  | relative file symlink                                            |
| `rules/machineroom.mdc` | absolute symlink                  | **omitted** — user rules live in Customize → Rules               |
| `hooks.json`            | absolute symlink                  | relative symlink; runtime JSON uses `python3 hooks/...` commands |
| `hooks/*.py`            | absolute symlink                  | relative file symlink                                            |

To apply the execution contract globally, paste the whole rule into Customize → Rules (Cursor keeps user rules in Settings and syncs them with the account, so no file can carry them). The pasted text keeps its YAML frontmatter (`description`, `alwaysApply: true`), like any other user rule:

```bash
bash scripts/cursor-user-rule.sh --copy   # whole rule, frontmatter included
```

The JSON result reports `scope`, `omitted`, `notes` and (on upgrades) `pruned`. A pre-existing foreign `~/.cursor/hooks.json` is never overwritten: the install fails closed with a `foreign file conflict`. To get the execution contract globally, paste `rules/machineroom.mdc` into Customize → Rules.

## Pi notes

Pi loads project skills from `.pi/skills/` and user skills from `~/.pi/agent/skills/`. Source: [Pi Configuration](https://pi.dev/docs/latest/configuration). Skill loading behavior: [Skills](https://pi.dev/docs/latest/skills).

After install or update of user-level skills, run `/reload` (or start a new Pi session) so `<available_skills>` picks up the catalog.

Quickstart (install a published release into the home runtime, then install project and user surfaces; the last line is the idempotent user rerun):

```bash
bash scripts/runtime-sync.sh install --version 8.0.1
bash scripts/install-pi.sh
bash scripts/install-pi.sh --user --yes --json
bash scripts/install.sh --harness pi --target /tmp/ai-pi --yes --json | jq .installed
bash scripts/install-pi.sh --user --yes --json | jq '{installed,changed,skipped}'
```

## Verified release bootstrap

With `gh`, `uv` and the selected harness available, this one-line flow clones the installer at an immutable tag, downloads the release assets, verifies SHA-256 and provenance before extraction, installs, and runs the doctor:

```bash
git clone --depth 1 --branch v7.1.1 https://github.com/Soluciones-Alexendros/machineroom.git /tmp/machineroom-7.1.1 && bash /tmp/machineroom-7.1.1/scripts/bootstrap.sh --version 7.1.1 --harness cursor --target /path/to/project --json
```

The bootstrap also accepts `--harness opencode` for project skills. Verified releases live under `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/releases/<archive-sha256>`. Reinstalling the same archive checks the existing files. Upgrading Cursor switches owned links to the new release and preserves other project files. Diagnostic environments are outside the release. A JSON installation result contains `cli` when the selected release ships the launcher.

Use `--harness pi` for the bootstrap flow, or the simpler native `pi install git:…@vX.Y.Z` command above. `--dry-run` performs no writes. A checksum, attestation, extraction or doctor failure prevents installation or triggers owned-resource rollback. No `curl | bash` is used.

## Release readiness vs publication

Local readiness aggregates deterministic and native gates; it does **not** create tags or releases:

```bash
make readiness
# requires MR_NATIVE_OPT_IN=1 for model e2e lanes; exit 3 (blocked/not_run) fails readiness
```

Publication remains a separate, operator-authorized step (`project-status` close stage). The GitHub `release` workflow uploads attested assets and runs a post-release smoke (download → checksum → attestation → bootstrap Pi/Cursor without models). A green smoke after an unauthorized local readiness run is not closure GO.

## Execution and privileges

Harnesses only need `SKILL.md` (plus `references/` / `scripts/` as linked). Mutating product operations are declared in `tools/execution/registry.yaml` and invoked via `run_registered` with approval — not via per-skill `execution.yaml` (forbidden under `skills/`). Skills may set `metadata.execution: <tool_id>`. `allowed-tools` is a catalog privilege ceiling by `metadata.type` (see ADR-0017); it does not authorize Cursor tools by itself.
