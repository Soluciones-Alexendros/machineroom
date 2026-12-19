#!/usr/bin/env bash
# Dependency health check. Usage: scripts/dep-health.sh [path]
set -euo pipefail
ROOT="${1:-.}"
cd "$ROOT"

echo "=== Dependency Health ==="

if [ -f package.json ]; then
  echo "--- npm outdated ---"
  npm outdated --json 2>/dev/null | head -c 1500 || true
  echo "--- npm audit (high/critical) ---"
  npm audit --json 2>/dev/null | python3 -c '
import sys, json
try:
  d = json.load(sys.stdin)
  vulns = d.get("vulnerabilities", {})
  high = sum(1 for v in vulns.values() if v.get("severity") in ("high","critical"))
  print(f"High/Critical: {high}")
except: print("parse failed")
' || true
fi

if [ -f requirements.txt ] || [ -f pyproject.toml ]; then
  echo "--- Python outdated / audit ---"
  if command -v pip-audit >/dev/null 2>&1; then
    pip-audit --format json 2>/dev/null | head -c 1000 || true
  else
    pip list --outdated 2>/dev/null | head -20 || true
  fi
fi

if [ -f Cargo.toml ]; then
  echo "--- cargo audit ---"
  cargo audit 2>/dev/null | head -30 || true
fi

if [ -f go.mod ]; then
  echo "--- go list outdated ---"
  go list -m -u all 2>/dev/null | grep '\[' | head -20 || true
  if command -v govulncheck >/dev/null 2>&1; then
    govulncheck ./... 2>/dev/null | head -20 || true
  fi
fi

echo "=== Done ==="
