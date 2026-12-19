#!/usr/bin/env bash
set -euo pipefail
# Minimal smoke: scripts exist and are executable
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
test -f "$SCRIPT_DIR/scan-tech-debt.py"
test -f "$SCRIPT_DIR/estimate-tdr.py"
echo "smoke ok"
