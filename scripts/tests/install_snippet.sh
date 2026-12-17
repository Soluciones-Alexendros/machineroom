#!/usr/bin/env bash
# Extract the one-command install block from docs/install.md and run it, so the
# documented command and the tested command are the same text (single source).
#
# Usage: install_snippet.sh [--version V] [--harness H] [--repo DIR] [--print]
#   --version  pin the release instead of resolving the latest tag (release smoke)
#   --harness  replaces the documented `--harness codex` (default: codex)
#   --repo     replaces the documented `--repo ~/Work/mi-proyecto`
#   --print    print the resulting block instead of running it
#
# Used by scripts/tests/test_install_snippet.sh (fake `gh`) and by the
# post-release smoke in .github/workflows/release.yml (real release).
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
HARNESS=codex
REPO=""
VERSION=""
PRINT=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version requires a value}"; shift 2 ;;
    --harness) HARNESS="${2:?--harness requires a value}"; shift 2 ;;
    --repo) REPO="${2:?--repo requires a value}"; shift 2 ;;
    --print) PRINT=true; shift ;;
    *) echo "ERROR: unknown argument: $1" >&2; exit 2 ;;
  esac
done

snippet=$(awk '
  /^## Instalación en un comando/ { section = 1; next }
  section && /^## / { exit }
  section && /^```bash$/ { block = 1; next }
  block && /^```$/ { exit }
  block { print }
' "$ROOT/docs/install.md")
needle='--harness codex --repo ~/Work/mi-proyecto'
if [[ -z "$snippet" || "$snippet" != *"$needle"* ]]; then
  echo "ERROR: install block not found or reshaped in docs/install.md" >&2
  exit 2
fi
replacement="--harness $HARNESS --repo ~/Work/mi-proyecto"
if [[ -n "$REPO" ]]; then
  replacement="--harness $HARNESS --repo $(printf '%q' "$REPO")"
fi
snippet=${snippet//"$needle"/"$replacement"}
if [[ -n "$VERSION" ]]; then
  if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.+-][0-9A-Za-z.-]+)?$ ]]; then
    echo "ERROR: --version must be an exact SemVer release" >&2
    exit 2
  fi
  latest='tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)'
  if [[ "$snippet" != *"$latest"* ]]; then
    echo "ERROR: tag resolution line not found in docs/install.md" >&2
    exit 2
  fi
  snippet=${snippet//"$latest"/"tag=v$VERSION"}
fi

if [[ "$PRINT" == true ]]; then
  printf '%s\n' "$snippet"
else
  bash -s <<<"$snippet"
fi
