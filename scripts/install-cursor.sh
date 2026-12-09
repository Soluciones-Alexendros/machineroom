#!/bin/bash
# DEPRECATED (retirada v11.0): usa scripts/install.sh --harness cursor|grok-build.
# Symlink skills/ into Cursor's project or user skills directory.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
exec bash "$HERE/lib/link-skills.sh" \
  --installer "scripts/install-cursor.sh" \
  --default-target "$ROOT/.cursor/skills" \
  --user-target "${HOME}/.cursor/skills" \
  --harness cursor \
  "$@"
