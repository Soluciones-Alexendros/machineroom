#!/bin/bash
# Canonical validation gate — wraps tools/validate/* (no duplicated rules).
#
# Usage: bash run-validation.sh [--pytest-only] [--smoke-only] [--check-index] [--skip-pytest]
#   default: full gate. --pytest-only: tests only. --smoke-only: router smoke.
#   --check-index: compare skill-index.json and skills/registry.yaml without rewriting them.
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

# Preflight (E10): falla rápido y con remediación si falta toolchain. En CI lo
# ejecuta el job `preflight`; aquí queda para `make validate` y uso local.
bash "$ROOT/scripts/preflight.sh"

# The Rust runtime is the canonical catalog generator: build it once and let
# generate.py delegate to it (the shim never reimplements the index).
echo "[0] native runtime (canonical catalog generator)"
if [ -z "${MR_BIN:-}" ] && [ -f "$ROOT/runtime/Cargo.toml" ]; then
  cargo build --locked --quiet --manifest-path "$ROOT/runtime/Cargo.toml" --bin mr
  export MR_BIN="$ROOT/runtime/target/debug/mr"
fi
if [ "$CHECK_INDEX" = 1 ]; then
  uv run --project tools python3 tools/skill-index/generate.py --check-existing --root "$ROOT"
elif [ -n "${MR_BIN:-}" ]; then
  "$MR_BIN" validate --root "$ROOT"
else
  uv run --project tools python3 tools/skill-index/generate.py --root "$ROOT"
fi

if [ "$FULL" = 1 ]; then
  echo "[1] skill_spec.py (catalog + frontmatter + domain)"
  uv run --project tools python3 tools/validate/skill_spec.py --root "$ROOT"

  echo "[2] skill_links.py"
  uv run --project tools python3 tools/validate/skill_links.py --root "$ROOT"

  echo "[3] release_coherence.py"
  uv run --project tools python3 tools/validate/release_coherence.py --root "$ROOT"

  echo "[3a] naming_gate.py (pre-8.0 name only where it is load-bearing)"
  uv run --project tools python3 tools/validate/naming_gate.py

  echo "[3b] render_execution_contract.py --check (generated surface rules)"
  uv run --project tools python3 tools/contracts/render_execution_contract.py --check --root "$ROOT"

  echo "[3b1] mr render --check (skills, profiles, rules, MCP)"
  if [ -n "${MR_BIN:-}" ]; then
    "$MR_BIN" render --check --root "$ROOT"
  else
    echo "ERROR: mr binary required for render --check" >&2
    exit 1
  fi

  echo "[3b2] contract_parity.py (neutral SSOT vs generated Cursor rule vs sessionStart pointer)"
  uv run --project tools python3 tools/validate/contract_parity.py

  echo "[3c] adr_index.py (ADR sequence and index)"
  uv run --project tools python3 tools/validate/adr_index.py --root "$ROOT"

  echo "[3d] project_stack.py (declared stack vs code)"
  uv run --project tools python3 tools/validate/project_stack.py --root "$ROOT"

  echo "[3e] agents.py (single agent profile registry + generated .cursor/agents)"
  uv run --project tools python3 tools/validate/agents.py --root "$ROOT"

  echo "[3f] docs_ssot.py (one source per instruction concept)"
  uv run --project tools python3 tools/validate/docs_ssot.py --root "$ROOT"

  echo "[3g] schema_ssot.py (shared schema definitions, no inlined copies)"
  uv run --project tools python3 tools/validate/schema_ssot.py --root "$ROOT"

  echo "[4] hygiene.py"
  uv run --project tools python3 tools/validate/hygiene.py --root "$ROOT"

  echo "[4b] execution registry (required)"
  PYTHONPATH="$ROOT/tools${PYTHONPATH:+:$PYTHONPATH}" \
    uv run --project tools python3 -m execution.registry --check --root "$ROOT"
  uv run --project tools python3 tools/contracts/validate_contracts.py --root "$ROOT"

  echo "[5] skills/registry.yaml drift (read-only, never rewritten)"
  uv run --project tools python3 tools/skill-index/generate.py --check-registry --root "$ROOT"

  echo "[5b] skill-index.json shim check (delegates to mr)"
  uv run --project tools python3 tools/skill-index/generate.py --check-existing --root "$ROOT"

  echo "[5c] frozen catalog snapshot"
  # Compare the catalog itself, not the product version, so patch releases do
  # not require a new snapshot while real catalog drift still fails.
  snapshot=$(ls -1 "$ROOT"/docs/architecture/skill-index-*.json | sort -V | tail -1)
  tmp=$(mktemp -d)
  uv run --project tools python3 tools/skill-index/generate.py --json --root "$ROOT" \
    | uv run --project tools python3 -c 'import json,sys; d=json.load(sys.stdin); d.pop("version", None); print(json.dumps(d, indent=2, sort_keys=True))' >"$tmp/current.json"
  uv run --project tools python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); d.pop("version", None); print(json.dumps(d, indent=2, sort_keys=True))' "$snapshot" >"$tmp/snapshot.json"
  diff -u "$tmp/snapshot.json" "$tmp/current.json"
  rm -rf "$tmp"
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

  echo "[8d] Documented install block verifies before it runs (N1, fake gh)"
  if command -v cargo >/dev/null 2>&1; then
    bash scripts/tests/test_install_snippet.sh
  else
    echo "[8d] not_run: cargo not found (preflight should have caught this)"
  fi

  echo "[8f] Parity matrix (Rust vs available Python references)"
  if command -v cargo >/dev/null 2>&1; then
    cargo test --locked --quiet --manifest-path runtime/Cargo.toml --test parity
  else
    echo "[8f] not_run: cargo not found (preflight should have caught this)"
  fi

  echo "[8g] Registered sandbox guest (bubblewrap + Landlock)"
  if ! command -v cargo >/dev/null 2>&1; then
    echo "[8g] not_run: cargo not found (preflight should have caught this)"
  elif ! bwrap --unshare-user --unshare-net --disable-userns --ro-bind / / true 2>/dev/null; then
    echo "[8g] not_run: bubblewrap cannot create user namespaces here"
  else
    cargo test --locked --quiet --manifest-path runtime/Cargo.toml --test registered_guest -- --ignored
  fi

  echo "[9] Bash syntax (scripts/ + run-validation.sh)"
  while IFS= read -r -d '' f; do
    bash -n "$f"
  done < <(find scripts skills tools -name '*.sh' -print0 2>/dev/null; printf '%s\0' run-validation.sh)

  echo "[9b] Shell scripts (bats)"
  if [ -x node_modules/.bin/bats ]; then
    node_modules/.bin/bats scripts/tests/shell
  else
    echo "[9b] not_run: bats not installed (npm ci)"
  fi
fi

echo "=== All checks passed ==="
