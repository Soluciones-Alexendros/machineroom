#!/usr/bin/env bash
# Compatibility dispatcher for the unified Machineroom installer.
# Canonical entrypoint: ./machineroom-install (tools/harness/installer_cli.py).
# Supported harnesses: grok-build | codex | opencode. Pi is no longer supported.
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
    --harness)
      HARNESS="${2:-}"; shift 2 ;;
    --target)
      TARGET="${2:-}"; shift 2 ;;
    --repo)
      TARGET="${2:-}"; shift 2 ;;
    --user) USER_MODE=true; shift ;;
    --components)
      COMPONENTS="${2:-}"; shift 2 ;;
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

NEW=(mr install)
if [[ "$UNINSTALL" == true ]]; then NEW=(mr uninstall); fi
NEW+=(--harness "${HARNESS:-all}")
if [[ "$USER_MODE" == true ]]; then
  NEW+=(--user)
else
  NEW+=(--repo "${TARGET:-$PWD}")
fi
if [[ -n "$COMPONENTS" && "$COMPONENTS" != "skills" ]]; then NEW+=(--components "$COMPONENTS"); fi
if [[ "$DRY_RUN" == true ]]; then NEW+=(--dry-run); fi
if [[ "$JSON_OUT" == true ]]; then NEW+=(--json); fi
REPLACEMENT="${NEW[*]}"
shim_deprecated() {
  local replacement="$1"
  printf "deprecated: use '%s' (legacy entry point; removed in v12)\n" "$replacement" >&2
  if [[ "${MR_SHIM_STRICT:-0}" == "1" ]]; then
    printf "MR_SHIM_STRICT=1: run '%s' instead of this shim\n" "$replacement" >&2
    exit 2
  fi
}
shim_deprecated "$REPLACEMENT"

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

ARGS=()
if [[ "$UNINSTALL" == true ]]; then
  ARGS+=(harness-uninstall)
else
  ARGS+=(harness-install)
fi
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
if [[ "$JSON_OUT" == true ]]; then ARGS+=(--json); fi
if [[ "$DRY_RUN" == true ]]; then ARGS+=(--dry-run); fi

PYTHONPATH="$ROOT/tools" exec python3 "$ROOT/tools/harness/installer_cli.py" "${ARGS[@]}"
