# Using the skills

## Grok Build, Codex CLI and OpenCode CLI

Link the catalog instead of copying it. See `docs/harness-setup.md`.

```bash
bash scripts/install.sh --harness grok-build --target .cursor/skills
bash scripts/install.sh --harness codex --target .codex/skills
bash scripts/install.sh --harness opencode --target .opencode/skills
bash scripts/install.sh --harness grok-build --user
bash scripts/install.sh --harness codex --user
bash scripts/install.sh --harness opencode --user
```

All three discover `SKILL.md` through its frontmatter (`name` + `description`). OpenCode V2 additionally ignores `allowed-tools` and treats `disable-model-invocation: true` as opt-out from model invocation; it still loads the skill by id.

## Manual use

Each `SKILL.md` is self-contained and readable: its `references/` expand by levels and its `scripts/` automate the repeatable parts (see each skill's tools section).

## Choosing a skill

- By family: see the table in [README](../README.md) and [TAXONOMY.md](TAXONOMY.md).
- `description` fields declare explicit limits (`Not for X → other-skill`); on overlap, follow that pointer.

## Variables de entorno (`.env`)

Plantilla versionada: [`.env.example`](../.env.example). El fichero `.env` (y `.env.*` salvo `.env.example`) está en `.gitignore` y `hygiene.py` falla si se versiona un `.env` real.

Carga en el shell (sin python-dotenv):

```bash
set -a
. ./.env
set +a
```

O con Make (si existe `.env`):

```bash
make validate   # el Makefile carga `.env` cuando está presente
```

Variables obligatorias para una operación concreta deben fallar con
`Falta la variable X: <ayuda>; ver .env.example` (`tools/contracts/env.py:require_env`).
Patrones privados locales: `MACHINEROOM_PRIVATE_PATTERNS`. En CI, el secreto
`HYGIENE_DENYLIST` (si no existe → paso `not_run` con aviso, nunca verde falso).

## Versioning

Each skill declares `metadata.version` in its frontmatter. When changing instructions, bump by magnitude:

```bash
python3 tools/version/bump.py --auto --type <major|minor|patch>
```

- `major`: incompatible update (breaking)
- `minor`: compatible new functionality
- `patch`: compatible fix

CI (`ci.yml` job `gates`) requires the bump on PRs with changed skills. To check locally:

```bash
python3 tools/version/bump.py --check --auto --base origin/main
```

The repo version lives in `package.json`. The annotated tag and GitHub Release are cut by `tools/version/cut_tag.py` from `main` when a changelog section has notes:

```bash
python3 tools/version/cut_tag.py --dry-run
```

## references/ structure (progressive loading)

Each skill follows the progressive loading pattern:

1. `SKILL.md` — self-contained start covering 80% of cases.
2. `references/` — detailed guides per topic, loaded only when the case needs them.
3. `scripts/` — automation utilities (never loaded into context, executed instead).

This keeps agent context light: only what the task needs gets read.

## Validation

Every skill must pass repo validation green:

```bash
bash run-validation.sh
```

Runs: spec (`skill_spec.py`), links (`skill_links.py`), release coherence, hygiene, version bump, pytest, smoke tests, and global `bash -n`. See [CONTRIBUTING.md](CONTRIBUTING.md) for the contribution process.
