#!/bin/bash
# DEPRECATED (retirada v11.0): usa scripts/install.sh --harness cursor|grok-build.
# Symlink skills/ into Cursor's project or user skills directory.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
REPLACEMENT="mr install --harness grok-build --repo <DIR> (or --user)"
printf "deprecated: use '%s' (legacy entry point; removed in v12)\n" "$REPLACEMENT" >&2
if [[ "${MR_SHIM_STRICT:-0}" == "1" ]]; then
  printf "MR_SHIM_STRICT=1: run '%s' instead of this shim\n" "$REPLACEMENT" >&2
  exit 2
fi
exec bash "$HERE/lib/link-skills.sh" \
  --installer "scripts/install-cursor.sh" \
  --default-target "$ROOT/.cursor/skills" \
  --user-target "${HOME}/.cursor/skills" \
  --harness cursor \
  "$@"
