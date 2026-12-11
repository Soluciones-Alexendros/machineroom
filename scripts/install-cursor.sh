#!/bin/bash
# Deprecated shim: delegates on the native adapter through scripts/install.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
exec bash "$HERE/install.sh" --harness grok-build "$@"
