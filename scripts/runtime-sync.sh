#!/usr/bin/env bash
# DEPRECATED (retirada v11.0): usa ./machineroom-install runtime-update.
# Materialize the machine runtime at $HOME/.machineroom from a verified release.
# `sync` refuses that path: the development checkout stays in the working tree.
# Migrates a legacy $HOME/.autoworkspace once (D2/H2: no two runtimes).
#
# Install/update always run the extracted release's harness.runtime (PYTHONPATH
# under the package tree), so a newer checkout can install an older release.
# Extraction uses the checkout bootstrap when present; otherwise a stdlib
# safe-extract so ~/.machineroom/scripts/runtime-sync.sh can self-update.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CMD="${1:-}"
shift || true
FROM="$ROOT"
VERSION=""
LATEST=false
DRY_RUN=false
JSON_OUT=false
HOME_DIR="${HOME}"
RUNTIME_NAME=".machineroom"
LEGACY_RUNTIME_NAME=".autoworkspace"

usage() {
  cat <<EOF
Usage:
  bash scripts/runtime-sync.sh install --version X.Y.Z [--dry-run] [--json]
  bash scripts/runtime-sync.sh update --latest [--dry-run] [--json]
  bash scripts/runtime-sync.sh update --version X.Y.Z [--dry-run] [--json]
  bash scripts/runtime-sync.sh rollback [--json]
  bash scripts/runtime-sync.sh sync [--from CHECKOUT] [--dry-run] [--json]
    Refused for \$HOME/.machineroom. That directory is a verified release,
    not a copy of the development checkout.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --from) FROM="${2:-}"; shift 2 ;;
    --version) VERSION="${2:-}"; shift 2 ;;
    --latest) LATEST=true; shift ;;
    --dry-run) DRY_RUN=true; shift ;;
    --json) JSON_OUT=true; shift ;;
    --help|-h) usage; exit 0 ;;
    *) echo "ERROR: unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

RUNTIME="${HOME_DIR}/${RUNTIME_NAME}"
LEGACY_RUNTIME="${HOME_DIR}/${LEGACY_RUNTIME_NAME}"

if [[ "$CMD" != "sync" && "$CMD" != "install" && "$CMD" != "update" && "$CMD" != "rollback" ]]; then
  usage
  exit 2
fi

case "$CMD" in
  install) NEW="mr install --version ${VERSION:-VERSION}" ;;
  update)
    if [[ "$LATEST" == true ]]; then NEW="mr update"; else NEW="mr update --version ${VERSION:-VERSION}"; fi
    if [[ "$DRY_RUN" == true ]]; then NEW+=" --check"; fi ;;
  rollback) NEW="mr rollback" ;;
  sync) NEW="mr install --source ${FROM}" ;;
esac
if [[ "$CMD" != "update" && "$DRY_RUN" == true ]]; then NEW+=" --dry-run"; fi
printf "deprecated: use '%s' (legacy entry point; removed in v12)\n" "$NEW" >&2
if [[ "${MR_SHIM_STRICT:-0}" == "1" ]]; then
  printf "MR_SHIM_STRICT=1: run '%s' instead of this shim\n" "$NEW" >&2
  exit 2
fi

if [[ "$CMD" == "sync" && -L "$RUNTIME" ]]; then
  echo "ERROR: runtime must be a real directory, not a symlink: $RUNTIME" >&2
  exit 1
fi

migrate_legacy() {
  if [[ -e "$LEGACY_RUNTIME" || -L "$LEGACY_RUNTIME" ]]; then
    if [[ -e "$RUNTIME" || -L "$RUNTIME" ]]; then
      echo "ERROR: two runtimes present: $LEGACY_RUNTIME and $RUNTIME; remove one" >&2
      exit 1
    fi
    if [[ -L "$LEGACY_RUNTIME" ]]; then
      echo "ERROR: legacy runtime must be a real directory, not a symlink: $LEGACY_RUNTIME" >&2
      exit 1
    fi
    if [[ "$DRY_RUN" == true ]]; then
      echo "dry-run: would move $LEGACY_RUNTIME -> $RUNTIME" >&2
      return 0
    fi
    mv -- "$LEGACY_RUNTIME" "$RUNTIME"
    echo "Migrated legacy runtime: $LEGACY_RUNTIME -> $RUNTIME" >&2
  fi
}

migrate_legacy

if [[ "$CMD" == "rollback" ]]; then
  if [[ "$DRY_RUN" == true || "$LATEST" == true || -n "$VERSION" ]]; then
    usage >&2
    exit 2
  fi
  ARGS=(rollback)
  if [[ "$JSON_OUT" == true ]]; then ARGS+=(--json); fi
  MR=$(command -v mr || true)
  [[ -n "$MR" ]] || { echo "not_run: native mr binary not found" >&2; exit 3; }
  exec "$MR" "${ARGS[@]}"
fi

# install/update are implemented once in the native runtime (`mr`).
# Delegate instead of keeping a second download/verify/sync path.
if [[ "$CMD" == "install" || "$CMD" == "update" ]]; then
  for dependency in gh; do
    if ! command -v "$dependency" >/dev/null 2>&1; then
      echo "not_run: required dependency not found: $dependency" >&2
      if [[ "$JSON_OUT" == true ]]; then
        printf '{"status":"not_run","action":"%s","detail":"required dependency not found: %s"}\n' "$CMD" "$dependency"
      fi
      exit 3
    fi
  done
  MR=$(command -v mr || true)
  [[ -n "$MR" ]] || { echo "not_run: native mr binary not found" >&2; exit 3; }
  if [[ "$CMD" == "update" ]]; then
    if [[ "$LATEST" == true && -n "$VERSION" ]]; then
      echo "ERROR: use either --latest or --version, not both" >&2
      exit 2
    fi
    if [[ "$LATEST" != true && -z "$VERSION" ]]; then
      echo "ERROR: update requires --latest or --version X.Y.Z" >&2
      usage
      exit 2
    fi
    ARGS=(runtime-sync)
    if [[ "$LATEST" == true ]]; then ARGS+=(--latest); else ARGS+=(--version "$VERSION"); fi
  else
    ARGS=(install --version "$VERSION")
  fi
  if [[ "$DRY_RUN" == true ]]; then ARGS+=(--dry-run); fi
  if [[ "$JSON_OUT" == true ]]; then ARGS+=(--json); fi
  exec "$MR" "${ARGS[@]}"
fi

if [[ "$CMD" == "sync" ]]; then
  FROM=$(cd "$FROM" && pwd)
  if [[ "$DRY_RUN" == true ]]; then
    echo "ERROR: home runtime only accepts a verified release (bash scripts/runtime-sync.sh install --version X.Y.Z); the development checkout stays in the working tree" >&2
    if [[ "$JSON_OUT" == true ]]; then
      printf '{"status":"failed","action":"sync","runtime":"%s"}\n' "$RUNTIME"
    fi
    exit 1
  fi
  export MR_SYNC_FROM="$FROM"
  export MR_SYNC_RUNTIME="$RUNTIME"
  set +e
  RESULT=$(PYTHONPATH="$ROOT/tools" JSON_OUT="$JSON_OUT" python3 - <<'PY'
import json
import os
import sys
from pathlib import Path
from harness.runtime import InstallFailure, format_failure, sync_payload

from_path = Path(os.environ["MR_SYNC_FROM"])
runtime = Path(os.environ["MR_SYNC_RUNTIME"])
json_out = os.environ.get("JSON_OUT") == "true"
try:
    manifest = sync_payload(from_path, runtime, origin="sync")
except InstallFailure as exc:
    print(format_failure(exc.component, exc.function, exc.detail), file=sys.stderr)
    if json_out:
        print(json.dumps({"status": "failed", "action": "sync", "runtime": str(runtime), "failures": [exc.to_dict()]}))
    raise SystemExit(1) from None
print(json.dumps({"status": "ok", "action": "sync", "runtime": str(runtime), **manifest}))
PY
)
  RC=$?
  set -e
  if [[ "$RC" -ne 0 ]]; then
    if [[ "$JSON_OUT" == true && -n "$RESULT" ]]; then
      echo "$RESULT"
    fi
    exit "$RC"
  fi
  if [[ "$JSON_OUT" == true ]]; then
    echo "$RESULT"
  else
    echo "Synced runtime at $RUNTIME"
    printf '%s\n' "$RESULT" | python3 -c 'import json,sys; d=json.load(sys.stdin); print("version=%s digest=%s…" % (d["version"], d["digest"][:12]))'
  fi
  exit 0
fi
