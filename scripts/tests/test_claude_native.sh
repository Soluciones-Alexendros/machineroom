#!/usr/bin/env bash
# Claude Code native discovery (level B) through `mr doctor --native`: the real
# `claude` binary must load the catalog that `mr install --harness claude-code`
# materialized in a throwaway project, with an isolated HOME.
#
# Usage: test_claude_native.sh --binaries DIR --payload DIR
# Exit: 0 pass · 1 failure · 2 usage · 3 blocked/not_run (no `claude` on PATH,
# or the binary could not start). Never reports a missing binary as a pass.
set -euo pipefail

BINARIES=""
PAYLOAD=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --binaries) BINARIES="${2:-}"; shift 2 ;;
    --payload) PAYLOAD="${2:-}"; shift 2 ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) printf 'unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
[ -n "$BINARIES" ] && [ -n "$PAYLOAD" ] || { sed -n '2,9p' "$0" >&2; exit 2; }

if ! command -v claude >/dev/null 2>&1; then
  echo "blocked: claude binary not on PATH" >&2
  exit 3
fi
[ -x "$BINARIES/mr" ] || { echo "not_run: mr missing under $BINARIES" >&2; exit 3; }
command -v python3 >/dev/null 2>&1 || { echo "not_run: python3 missing" >&2; exit 3; }

TMP=$(mktemp -d /tmp/machineroom-claude-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
export HOME="$TMP/home" XDG_DATA_HOME="$TMP/data" XDG_CONFIG_HOME="$TMP/config" XDG_CACHE_HOME="$TMP/cache"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$TMP/project"
MR="$BINARIES/mr"
RUNTIME="$XDG_DATA_HOME/machineroom/current"
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$PAYLOAD/package.json")

"$MR" install --version "$VERSION" --source "$PAYLOAD" --allow-unauthenticated --json >/dev/null
"$MR" install --harness claude-code --repo "$TMP/project" --verify --json >/dev/null
set +e
"$MR" doctor --harness claude-code --target "$TMP/project" --source "$RUNTIME" --native --json >"$TMP/doctor.json"
set -e

python3 - "$TMP/doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
check = next((c for c in report.get("checks", []) if c["id"] == "claude-code-native-discovery"), None)
if check is None:
    print("fail: mr doctor --native did not report claude-code-native-discovery", file=sys.stderr)
    sys.exit(1)
print(f"claude-code-native-discovery: {check['outcome']} — {check.get('detail', '')}")
sys.exit({"pass": 0, "not_run": 3, "blocked": 3}.get(check["outcome"], 1))
PY
