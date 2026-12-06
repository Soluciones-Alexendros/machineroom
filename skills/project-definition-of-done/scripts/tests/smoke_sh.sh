#!/usr/bin/env bash
set -euo pipefail
# Minimal smoke: scripts exist; static inventory sees Node+Python+Rust on this checkout
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
test -f "$SCRIPT_DIR/scan-tech-debt.py"
test -f "$SCRIPT_DIR/estimate-tdr.py"
test -f "$(dirname "${BASH_SOURCE[0]}")/test_fase3_sondas.py"
python3 "$SCRIPT_DIR/scan-tech-debt.py" "$REPO_ROOT" --mode static | python3 -c '
import json, sys
data = json.load(sys.stdin)
langs = set(data.get("languages") or [])
assert {"node", "python", "rust"} <= langs, langs
assert data.get("readiness", {}).get("dictamen") in {"blocked", "probes_complete"}
print("inventory ok", sorted(langs))
'
echo "smoke ok"
