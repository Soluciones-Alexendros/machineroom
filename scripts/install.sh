#!/usr/bin/env bash
# Deprecated compatibility shim: delegates to the native `mr` binary.
# Canonical entrypoint: mr install --harness grok-build|codex|opencode.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

HARNESS=""
TARGET=""
USER_MODE=false
DRY_RUN=false
JSON_OUT=false
UNINSTALL=false
COMPONENTS="skills"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --harness) HARNESS="${2:-}"; shift 2 ;;
    --target) TARGET="${2:-}"; shift 2 ;;
    --repo) TARGET="${2:-}"; shift 2 ;;
    --user) USER_MODE=true; shift ;;
    --components) COMPONENTS="${2:-}"; shift 2 ;;
    --yes|-y) shift ;;
    --json) JSON_OUT=true; shift ;;
    --dry-run) DRY_RUN=true; shift ;;
    --uninstall) UNINSTALL=true; shift ;;
    --help|-h)
      cat <<'HELP'
Usage: bash scripts/install.sh --harness grok-build|codex|opencode [--repo DIR|--target DIR] [--user] [--components skills|full] [--dry-run] [--uninstall] [--json]

  --harness     Target harness. `cursor` is accepted as a legacy alias of grok-build.
  --target      Project root (legacy alias of --repo). Defaults to the current directory.
  --repo        Project root for project-scope installs.
  --user        Install into the harness user directory instead of a project.
  --components  `full` is only valid for grok-build.
  --uninstall   Remove only resources recorded in the installer manifest.
HELP
      exit 0 ;;
    --*) echo "ERROR: unknown flag $1" >&2; exit 2 ;;
    *) echo "ERROR: positional args are not supported; use --target DIR" >&2; exit 2 ;;
  esac
done

case "$HARNESS" in
  cursor) HARNESS="grok-build" ;;
  pi) echo "ERROR: Pi is no longer supported; use grok-build, codex or opencode" >&2; exit 2 ;;
esac
case "$HARNESS" in
  grok-build|codex|opencode) ;;
  *) echo "ERROR: --harness grok-build|codex|opencode required" >&2; exit 2 ;;
esac
case "$COMPONENTS" in
  skills) ;;
  full)
    if [[ "$HARNESS" != "grok-build" ]]; then
      echo "ERROR: --components full is only supported for grok-build" >&2
      exit 2
    fi ;;
  *) echo "ERROR: --components must be skills|full" >&2; exit 2 ;;
esac

REPLACEMENT="mr install --harness $HARNESS"
if [[ "$UNINSTALL" == true ]]; then REPLACEMENT="mr uninstall --harness $HARNESS"; fi
printf "deprecated: use '%s' (legacy entry point; removed in v12)\n" "$REPLACEMENT" >&2
if [[ "${MR_SHIM_STRICT:-0}" == "1" ]]; then
  printf "MR_SHIM_STRICT=1: run '%s' instead of this shim\n" "$REPLACEMENT" >&2
  exit 2
fi

find_mr() {
  if [[ -n "${MR_BIN:-}" ]]; then printf '%s' "$MR_BIN"; return 0; fi
  if [[ -x "$ROOT/bin/mr" ]]; then printf '%s' "$ROOT/bin/mr"; return 0; fi
  if [[ -x "${HOME}/.machineroom/bin/mr" ]]; then printf '%s' "${HOME}/.machineroom/bin/mr"; return 0; fi
  if command -v mr >/dev/null 2>&1; then command -v mr; return 0; fi
  return 1
}
MR=$(find_mr) || {
  if [[ "$DRY_RUN" == true ]]; then
    # Source checkouts without a built mr can still prove that --dry-run writes nothing.
    if [[ "$JSON_OUT" == true ]]; then
      printf '{"status":"simulated","harness":"%s","target":"%s","dry_run":true,"detail":"native mr binary not found; nothing was written"}\n' \
        "$HARNESS" "${TARGET:-$PWD}"
    else
      printf 'dry-run: native mr binary not found; nothing was written for %s at %s\n' \
        "$HARNESS" "${TARGET:-$PWD}"
    fi
    exit 0
  fi
  echo "not_run: native mr binary not found" >&2
  exit 3
}

ARGS=(install)
if [[ "$UNINSTALL" == true ]]; then ARGS=(uninstall); fi
ARGS+=(--harness "$HARNESS")
if [[ "$USER_MODE" == true ]]; then
  ARGS+=(--user)
else
  # Accept the flat skills directory forms used by the legacy installers.
  case "$TARGET" in
    .cursor/skills|*/.cursor/skills) TARGET="${TARGET%/.cursor/skills}"; TARGET="${TARGET:-.}" ;;
    .agents/skills|*/.agents/skills|.codex/skills|*/.codex/skills) TARGET=$(dirname "$(dirname "$TARGET")") ;;
    .opencode/skills|*/.opencode/skills) TARGET="${TARGET%/.opencode/skills}"; TARGET="${TARGET:-.}" ;;
  esac
  ARGS+=(--repo "${TARGET:-$PWD}")
fi
if [[ "$COMPONENTS" != "skills" ]]; then ARGS+=(--components "$COMPONENTS"); fi
if [[ "$DRY_RUN" == true ]]; then ARGS+=(--dry-run); fi
if [[ "$JSON_OUT" == true ]]; then ARGS+=(--json); fi

exec "$MR" "${ARGS[@]}"
