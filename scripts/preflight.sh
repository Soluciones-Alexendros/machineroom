#!/usr/bin/env bash
# E10 toolchain preflight: fail fast with remediation instead of a late,
# confusing error inside a validation lane.
#
# Used by `scripts/preflight.sh` callers (CI preflight job and run-validation.sh).
# `MR_PREFLIGHT_SKIP=1` skips the check for environments that provide the tools
# another way; it never turns a missing tool into a PASS.
set -euo pipefail

if [ "${MR_PREFLIGHT_SKIP:-0}" = "1" ]; then
  echo "preflight: skipped by MR_PREFLIGHT_SKIP=1"
  exit 0
fi

missing_tools=()
check_tool() {
  local cmd="$1" hint="$2"
  if ! command -v "$cmd" >/dev/null 2>&1; then
    missing_tools+=("$cmd — $hint")
  fi
}

check_tool uv "instala uv: https://docs.astral.sh/uv/getting-started/installation/"
check_tool cargo "instala Rust: https://rustup.rs"
check_tool node "instala Node 22+ (nvm o el paquete de tu distro)"
check_tool gh "instala GitHub CLI: https://cli.github.com"

if [ "${#missing_tools[@]}" -gt 0 ]; then
  echo "ERROR: preflight de toolchain incompleto:" >&2
  for item in "${missing_tools[@]}"; do
    echo "  - $item" >&2
  done
  echo "Instálalos o ejecuta con MR_PREFLIGHT_SKIP=1 si sabes lo que haces." >&2
  exit 2
fi

echo "preflight: uv, cargo, node y gh disponibles"
