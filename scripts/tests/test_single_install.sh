#!/usr/bin/env bash
# Single install for Claude Code, Grok Build and OpenCode (ADR-0033), on one clean HOME:
#   runtime install -> mr install --harness all --user -> one catalog in ~/.claude,
#   OpenCode config-only with its MCP entry, nothing in ~/.cursor or ~/.agents ->
#   mr doctor --harness all --user passes -> an extra codex install is reported as a
#   duplicate -> uninstalls leave foreign OpenCode config intact.
#
# Usage: test_single_install.sh --binaries DIR --payload DIR [--work DIR]
# Needs only bash, coreutils and grep (runs inside a bare archlinux image).
# Exit: 0 pass · 1 failure · 2 usage · 3 not_run (a real dependency is missing).
set -euo pipefail

BINARIES=""
PAYLOAD=""
WORK=""

usage() {
  sed -n '2,10p' "$0"
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --binaries) BINARIES="${2:-}"; shift 2 ;;
    --payload) PAYLOAD="${2:-}"; shift 2 ;;
    --work) WORK="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done

if [ -z "$BINARIES" ] || [ -z "$PAYLOAD" ]; then
  usage >&2
  exit 2
fi
if [ ! -x "$BINARIES/mr" ]; then
  printf 'not_run: mr missing under %s\n' "$BINARIES" >&2
  exit 3
fi
if [ ! -f "$PAYLOAD/machineroom.lock" ]; then
  printf 'not_run: payload without machineroom.lock: %s\n' "$PAYLOAD" >&2
  exit 3
fi

if [ -z "$WORK" ]; then
  WORK="$(mktemp -d)"
  trap 'rm -rf "$WORK"' EXIT
fi
mkdir -p "$WORK"
WORK="$(cd "$WORK" && pwd)"
export HOME="$WORK/home"
export XDG_DATA_HOME="$WORK/data"
export XDG_CONFIG_HOME="$WORK/config"
export XDG_CACHE_HOME="$WORK/cache"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
unset MR_CORE
cd "$WORK"

MR="$BINARIES/mr"
RUNTIME="$XDG_DATA_HOME/machineroom/current"
OPENCODE="$XDG_CONFIG_HOME/opencode"
OUT="$WORK/last.json"
ERR="$WORK/last.err"

fail() {
  printf 'FAIL: %s\n' "$*" >&2
  printf -- '--- last stdout ---\n' >&2
  cat "$OUT" >&2 2>/dev/null || true
  printf -- '--- last stderr ---\n' >&2
  cat "$ERR" >&2 2>/dev/null || true
  exit 1
}

# run <expected-exit> <command...>
run() {
  local expected="$1"
  shift
  printf '+ %s\n' "$*"
  set +e
  "$@" >"$OUT" 2>"$ERR"
  local rc=$?
  set -e
  [ "$rc" -eq "$expected" ] || fail "exit $rc (expected $expected): $*"
}

# check <id> <outcome>: the last doctor report has that check with that outcome.
check() {
  grep -qF "\"id\":\"$1\",\"level\":\"" "$OUT" || fail "doctor report has no $1"
  grep -qE "\"id\":\"$1\",\"level\":\"[^\"]*\",\"outcome\":\"$2\"" "$OUT" ||
    fail "$1 is not $2"
  printf 'ok: %s %s\n' "$1" "$2"
}

doctor() {
  run "$1" "$MR" doctor --harness all --user --source "$RUNTIME" --json
}

printf '\n=== runtime ===\n'
version="$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
  "$PAYLOAD/package.json" | sed -n '1p')"
run 0 "$MR" install --version "$version" --source "$PAYLOAD" --allow-unauthenticated --json

printf '\n=== single install ===\n'
mkdir -p "$OPENCODE"
printf '{"theme":"dark"}\n' >"$OPENCODE/opencode.json"
run 0 "$MR" install --harness all --user --verify --json
grep -qF '"claude-code":{' "$OUT" || fail "claude-code missing from install all"
grep -qF '"components":"config"' "$OUT" || fail "opencode was not installed config-only"
[ -f "$HOME/.claude/.machineroom-install.json" ] || fail "no claude-code catalog"
skills="$(find "$HOME/.claude/skills" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')"
[ "$skills" -gt 0 ] || fail "claude-code catalog is empty"
[ ! -e "$HOME/.cursor" ] || fail "install all wrote ~/.cursor"
[ ! -e "$HOME/.agents" ] || fail "install all wrote ~/.agents"
if [ -d "$OPENCODE/skills" ] &&
  [ -n "$(find "$OPENCODE/skills" -mindepth 1 -maxdepth 1 -print -quit)" ]; then
  fail "opencode received its own skill copies"
fi
[ -f "$OPENCODE/agents/mr-verifier.md" ] || fail "opencode agents missing"
grep -qF '"theme": "dark"' "$OPENCODE/opencode.json" || fail "foreign opencode key lost"
grep -qF "$RUNTIME/bin/mr-mcp" "$OPENCODE/opencode.json" || fail "opencode MCP entry missing"
printf 'ok: %s skills once in ~/.claude; opencode config + MCP\n' "$skills"

printf '\n=== doctor ===\n'
doctor 0
check claude-code-skill-links pass
check opencode-skill-links pass
check opencode-single-catalog pass
check opencode-mcp pass
check discovery-duplicates pass

printf '\n=== extra codex copy is a duplicate ===\n'
run 0 "$MR" install --harness codex --user --json
doctor 0
check discovery-duplicates fail
run 0 "$MR" uninstall --harness codex --user --json
doctor 0
check discovery-duplicates pass

printf '\n=== uninstall ===\n'
run 0 "$MR" uninstall --harness opencode --user --json
grep -qF '"theme": "dark"' "$OPENCODE/opencode.json" || fail "uninstall lost foreign key"
if grep -qF 'machineroom' "$OPENCODE/opencode.json"; then
  fail "uninstall left the MCP entry"
fi
run 0 "$MR" uninstall --harness claude-code --user --json
[ ! -f "$HOME/.claude/.machineroom-install.json" ] || fail "claude-code manifest left behind"

printf '\ntest_single_install: PASS\n'
