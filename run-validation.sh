#!/bin/bash
# Canonical validation gate — wraps tools/validate/* (no duplicated rules).
#
# Usage: bash run-validation.sh [--pytest-only] [--smoke-only] [--check-index] [--skip-pytest]
#   default: full gate. --pytest-only: tests only. --smoke-only: router smoke.
#   --check-index: compare skill-index.json without rewriting it.
#   --skip-pytest: full gate without the pytest block (CI: coverage lives in pipeline-python).
set -euo pipefail

ONLY_PYTEST=0
ONLY_SMOKE=0
CHECK_INDEX=0
SKIP_PYTEST=0
for arg in "$@"; do
  case "$arg" in
    --pytest-only) ONLY_PYTEST=1 ;;
    --smoke-only) ONLY_SMOKE=1 ;;
    --check-index) CHECK_INDEX=1 ;;
    --skip-pytest) SKIP_PYTEST=1 ;;
    --help|-h)
      echo "Usage: bash run-validation.sh [--pytest-only] [--smoke-only] [--check-index] [--skip-pytest]"
      exit 0
      ;;
    *)
      echo "ERROR: invalid flag: $arg" >&2
      exit 2
      ;;
  esac
done
if [ "$ONLY_PYTEST" = 1 ] && [ "$SKIP_PYTEST" = 1 ]; then
  echo "ERROR: --pytest-only and --skip-pytest are mutually exclusive" >&2
  exit 2
fi
FULL=1
if [ "$ONLY_PYTEST" = 1 ] || [ "$ONLY_SMOKE" = 1 ]; then FULL=0; fi

ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$ROOT"

echo "=== Machineroom validation (canonical) ==="

INDEX_MODE=--check
if [ "$CHECK_INDEX" = 1 ]; then INDEX_MODE=--check-existing; fi

if [ "$FULL" = 1 ]; then
  echo "[1] skill_spec.py (catalog + frontmatter + domain)"
  uv run --project tools python3 tools/validate/skill_spec.py --root "$ROOT"

  echo "[2] skill_links.py"
  uv run --project tools python3 tools/validate/skill_links.py --root "$ROOT"

  echo "[3] release_coherence.py"
  uv run --project tools python3 tools/validate/release_coherence.py --root "$ROOT"

  echo "[3a] naming_gate.py (pre-8.0 name only where it is load-bearing)"
  uv run --project tools python3 tools/validate/naming_gate.py

  echo "[3b] contract_parity.py (rule SSOT vs sessionStart pointer)"
  uv run --project tools python3 tools/validate/contract_parity.py

  echo "[4] hygiene.py"
  uv run --project tools python3 tools/validate/hygiene.py --root "$ROOT"

  echo "[4b] execution registry (required)"
  PYTHONPATH="$ROOT/tools${PYTHONPATH:+:$PYTHONPATH}" \
    uv run --project tools python3 -m execution.registry --check --root "$ROOT"
  uv run --project tools python3 tools/contracts/validate_contracts.py --root "$ROOT"

  echo "[5] skill-index.json generate + marker check"
  uv run --project tools python3 tools/skill-index/generate.py "$INDEX_MODE" --root "$ROOT"

  echo "[5b] frozen catalog snapshot"
  uv run --project tools python3 tools/skill-index/generate.py --json --root "$ROOT" | diff -q - docs/architecture/skill-index-10.1.0.json
fi

if [ "$CHECK_INDEX" = 1 ] && [ "$FULL" = 0 ]; then
  python3 tools/skill-index/generate.py "$INDEX_MODE" --root "$ROOT"
fi

if [ "$FULL" = 1 ] || [ "$ONLY_SMOKE" = 1 ]; then
  echo "[6] Router smoke (selection only — not behavior proof)"
  python3 tools/skill-router/route.py "por donde empiezo con este repo" --top 2
  python3 tools/skill-router/route.py "limpia mi sistema" --top 2
  python3 tools/skill-router/route.py "refactoriza este código aplicando clean code" --top 2
fi

if { [ "$FULL" = 1 ] && [ "$SKIP_PYTEST" = 0 ]; } || [ "$ONLY_PYTEST" = 1 ]; then
  echo "[7] Pytest tools/ + skills (install + execution included)"
  uv run --project tools pytest tools/ \
    skills/local-maintenance/scripts/tests/ \
    skills/web-compliance/tests/ \
    skills/local-security/scripts/tests/ \
    -q
elif [ "$FULL" = 1 ] && [ "$SKIP_PYTEST" = 1 ]; then
  echo "[7] Pytest skipped (--skip-pytest; coverage owned by pipeline-python in CI)"
fi

if [ "$FULL" = 1 ]; then
  echo "[8] Install scripts matrix"
  bash scripts/tests/test_install.sh

  echo "[8b] Execution E2E mínimo"
  bash scripts/tests/test_execution_e2e.sh

  echo "[8c] Cross-version runtime install"
  bash scripts/tests/test_runtime_cross_version.sh

  echo "[8d] Bootstrap fixture (git archive)"
  bash scripts/tests/test_bootstrap.sh

  echo "[9] Bash syntax (scripts/ + root wrappers)"
  while IFS= read -r -d '' f; do
    bash -n "$f"
  done < <(find scripts skills tools -name '*.sh' -print0 2>/dev/null; printf '%s\0' run-validation.sh machineroom)
fi

echo "=== All checks passed ==="
