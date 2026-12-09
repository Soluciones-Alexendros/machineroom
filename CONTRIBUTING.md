# Contributing

### Propósito de este documento

- **Objetivos:** Cómo añadir o cambiar skills, bump de versión, gates locales y de CI, y convenciones de PR en este repositorio.
- **Estructura:** Esta meta-sección → skills → versionado → smoke → PRs → issues → planificación.
- **Contenido a integrar según contexto:** Árbol de skills en [docs/STANDARD.md](docs/STANDARD.md). Canon de flota en [docs/REUTILIZACION.md](docs/REUTILIZACION.md) y `templates/product/`. Merge: `gh pr merge --auto --squash` ([templates/product/AGENTS.md](templates/product/AGENTS.md) §5).

## Adding or changing a skill

1. The directory must match the frontmatter `name` (kebab-case).
2. Frontmatter must declare `metadata.language: en` and `metadata.type: atomic|orchestrator|router|audit` — every skill is written in English.
3. Follow [docs/STANDARD.md](docs/STANDARD.md): complete frontmatter (including `type`), body ≤ 500 lines and ≤ 5000 tokens, taxonomy in [docs/TAXONOMY.md](docs/TAXONOMY.md), canonical headings.
4. No trailing whitespace — CI rejects it.
5. Record changes in [CHANGELOG.md](CHANGELOG.md).
6. Pass local validation green before the PR:

```bash
uv sync --frozen --project tools
make validate
# equivalent: uv run bash run-validation.sh
```

## Severity levels (`metadata.version` bump)

| Type    | When to use                                                              | Example                                             |
| ------- | ------------------------------------------------------------------------ | --------------------------------------------------- |
| `major` | Incompatible change: restructures, removes sections, or changes behavior | Merging two skills, changing the frontmatter format |
| `minor` | Compatible new functionality: adds sections, references, or scripts      | Adding `references/new-guide.md`                    |
| `patch` | Compatible fix: typo, broken link, minor tweak                           | Fixing a URL, formatting a table                    |

Canonical: `--type major|minor|patch` (`bump.py` also accepts Spanish aliases).

The **repo** version (`package.json`) goes up on publish. A change to a released CHANGELOG.md section, `.github/workflows/release.yml`, or `tools/version/cut_tag.py` requires `package.json` to stay ahead of the last tag.

## Smoke tests

Every skill with `.py` or `.sh` executables outside `tests/` ships `scripts/tests/smoke_sh.sh`. It runs the tools on synthetic data and checks the output. CI runs it alone.

```bash
bash skills/<skill>/scripts/tests/smoke_sh.sh
```

## PRs

- Describe which skill changes and why; bump `metadata.version` when instructions change (`python3 tools/version/bump.py --auto --type <major|minor|patch>`; CI enforces it in `ci.yml` job `gates`).
- CI: único required check `ci-gate` en `ci.yml` (jobs internos: `gates`, `validate`, pipelines, scanners). All must be green.
- Auto-merge: `gh pr merge --auto --squash` (prohibidos `--merge`, `--rebase`, `--admin`). Flujo `plan/*` cuando aplique la norma de flota.
- Do not commit residues (`__pycache__/`, `.pytest_cache/`, `.log`, `.tmp`): they are in `.gitignore` and CI rejects them when tracked by git.
- PR template de producto: [`templates/product/.github/PULL_REQUEST_TEMPLATE.md`](templates/product/.github/PULL_REQUEST_TEMPLATE.md) (copiar al repo de producto).
- Conventional Commits. Renovate is the only dependency update bot; do not add `dependabot.yml` for version updates.
- Contacto de conducta / ops: **operaciones@alexendros.dev** (ver `CODE_OF_CONDUCT.md` / plantilla).

## GitHub ruleset (operator clicks)

[`.github/CODEOWNERS`](.github/CODEOWNERS) is informational by itself: it names owners but does **not** block merges until the repository ruleset requires it.

When the operator chooses to harden `main` (or the protected branch set) in the GitHub UI — **Settings → Rules → Rulesets** (or the equivalent branch/ruleset screen) — enable these two options by clicking them in the ruleset editor. Do not invent or commit ruleset JSON from this doc:

1. **Require signed commits** — every commit on the protected ref must carry a verified signature.
   Already enforced on `main` / `plan/*` rulesets (`required_signatures`).
2. **Require review from Code Owners** — changes that touch paths listed in `CODEOWNERS` need an approving review from the listed owner(s).
   Currently **off** (`require_code_owner_review: false`); enable only with an explicit operator click.

These toggles are an operator act on GitHub. Documenting them here does not activate them.

## Issues

Use the `.github/ISSUE_TEMPLATE/` templates (bug or skill proposal/improvement).

## Task planning

For multi-step projects or research tasks, keep `task_plan.md`, `findings.md`, and `progress.md` on disk.

## Product template sync

`templates/product/` mirrors the canon skeleton for new repos. Not every file is a
literal copy: the template uses product placeholders (title, copyright, commands), so
it diverges on purpose.

- The list of files shared by the root and the template lives in
  [`templates/product/.template-sync.json`](templates/product/.template-sync.json):
  `literal` must be byte-identical, `divergent` differs by design.
- Adding a file to both trees without declaring it makes
  `tools/validate/release_coherence.py` fail in CI.
- When you update a shared file: update the root first, then either copy it to the
  template (and keep it in `literal`) or adapt the placeholder version (and keep it
  in `divergent`). Update the manifest in the same commit.
