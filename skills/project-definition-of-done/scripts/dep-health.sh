#!/usr/bin/env bash
# Dependency health check. Usage: scripts/dep-health.sh [path]
set -euo pipefail
ROOT="${1:-.}"
cd "$ROOT"

echo "=== Dependency Health ==="

# Sin herramienta no hay dato: se dice, en vez de dejar la sección vacía.
need() {
  command -v "$1" >/dev/null 2>&1 && return 0
  echo "not_run: $1 no está instalado"
  return 1
}

if [ -f package.json ]; then
  echo "--- npm outdated ---"
  if need npm; then npm outdated --json 2>/dev/null | head -c 1500 || true; fi
  echo "--- npm audit (high/critical) ---"
  if need npm; then
    npm audit --json 2>/dev/null | python3 -c '
import sys, json
try:
  # Sin lockfile o sin red npm responde {"error": ...}, no una lista vacía.
  vulns = json.load(sys.stdin)["vulnerabilities"]
  high = sum(1 for v in vulns.values() if v.get("severity") in ("high","critical"))
  print(f"High/Critical: {high}")
except (ValueError, KeyError, TypeError, AttributeError):
  print("not_run: npm audit no devolvió un informe")
' || true
  fi
fi

if [ -f requirements.txt ] || [ -f pyproject.toml ]; then
  echo "--- Python outdated / audit ---"
  if command -v pip-audit >/dev/null 2>&1; then
    pip-audit --format json 2>/dev/null | head -c 1000 || true
  elif need pip; then
    echo "pip-audit no está instalado: solo versiones, sin CVE"
    pip list --outdated 2>/dev/null | head -20 || true
  fi
fi

if [ -f Cargo.toml ]; then
  echo "--- cargo audit ---"
  if need cargo-audit; then cargo audit 2>/dev/null | head -30 || true; fi
fi

if [ -f go.mod ]; then
  echo "--- go list outdated ---"
  if need go; then go list -m -u all 2>/dev/null | grep '\[' | head -20 || true; fi
  if need govulncheck; then
    govulncheck ./... 2>/dev/null | head -20 || true
  fi
fi

echo "=== Done ==="
