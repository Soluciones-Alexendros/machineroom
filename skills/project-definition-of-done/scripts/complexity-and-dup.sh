#!/usr/bin/env bash
# Quick complexity and duplication helpers. Usage: scripts/complexity-and-dup.sh [path]
set -euo pipefail
ROOT="${1:-.}"
cd "$ROOT"

echo "=== Complexity & Duplication Scan ==="

# Python radon
if command -v radon >/dev/null 2>&1 && { [ -f pyproject.toml ] || [ -f setup.py ] || [ -f requirements.txt ]; }; then
  echo "--- Python radon cc (average) ---"
  radon cc -a -s . || true
fi

# ESLint complexity (only the project's own ESLint; npx must not download one)
if [ -f package.json ] && command -v npx >/dev/null 2>&1; then
  echo "--- ESLint complexity rules (sample) ---"
  if npx --no-install eslint --version >/dev/null 2>&1; then
    npx --no-install eslint . --rule 'complexity: [warn, 15]' --format stylish 2>/dev/null | head -40 || true
  else
    echo "not_run: eslint is not installed in this project"
  fi
fi

# jscpd duplication
if command -v npx >/dev/null 2>&1; then
  echo "--- Duplication (jscpd) ---"
  report=$(npx --yes jscpd . --threshold 3 --reporters console 2>/dev/null | tail -20 || true)
  echo "${report:-not_run: jscpd produced no report}"
else
  echo "--- Duplication (jscpd) ---"
  echo "not_run: npx is not installed"
fi

# Go gocyclo if available
if command -v gocyclo >/dev/null 2>&1 && [ -f go.mod ]; then
  echo "--- Go gocyclo (>15) ---"
  gocyclo -over 15 . || true
fi

echo "=== Done ==="
