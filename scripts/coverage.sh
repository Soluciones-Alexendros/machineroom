#!/usr/bin/env bash
# Product coverage: measure every lane and compare with the versioned baseline.
#
#   bash scripts/coverage.sh            # measure + ratchet
#   bash scripts/coverage.sh --update   # measure + raise config/coverage-baseline.json
#
# Lanes: python (pytest, branches, subprocesses), runtime (cargo llvm-cov on
# runtime/) and ui (cargo llvm-cov on ui/src-tauri). Reports land in
# .coverage-reports/<lane>.json. A lane whose tool is missing or whose tests
# fail leaves no report, so the ratchet reports it as not_run (exit 3), never
# as a pass. Exit codes follow tools/validate/coverage_ratchet.py.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
REPORTS="$ROOT/.coverage-reports"
cd "$ROOT"

update=()
case "${1:-}" in
  "") ;;
  --update) update=(--update) ;;
  *)
    echo "usage: scripts/coverage.sh [--update]" >&2
    exit 2
    ;;
esac

mkdir -p "$REPORTS/python"
failed=0

# Lanes run under `||`, where errexit is off: every step must propagate its failure.
lane_python() {
  rm -f "$REPORTS/python.json" "$REPORTS"/python/.coverage*
  COVERAGE_RCFILE="$ROOT/config/coverage.toml" \
    uv run --project tools --frozen pytest -q -p no:cacheprovider \
    --cov --cov-config=config/coverage.toml --cov-report= || return 1
  uv run --project tools --frozen coverage json --rcfile=config/coverage.toml \
    -q -o "$REPORTS/python.json"
}

lane_llvm() {
  local lane="$1" manifest="$2"
  rm -f "$REPORTS/$lane.json" "$REPORTS/$lane.json.tmp"
  if ! cargo llvm-cov --version >/dev/null 2>&1; then
    echo "coverage: $lane: cargo-llvm-cov missing" >&2
    return 1
  fi
  cargo llvm-cov --locked --manifest-path "$manifest" --summary-only --json \
    --output-path "$REPORTS/$lane.json.tmp" || return 1
  mv "$REPORTS/$lane.json.tmp" "$REPORTS/$lane.json"
}

lane_python || { echo "coverage: python lane failed" >&2; failed=1; }
lane_llvm runtime runtime/Cargo.toml || { echo "coverage: runtime lane failed" >&2; failed=1; }
lane_llvm ui ui/src-tauri/Cargo.toml || { echo "coverage: ui lane failed" >&2; failed=1; }

status=0
uv run --project tools --frozen python3 tools/validate/coverage_ratchet.py \
  --root "$ROOT" "${update[@]}" || status=$?
if [ "$failed" = 1 ] && [ "$status" = 0 ]; then
  status=3
fi
exit "$status"
