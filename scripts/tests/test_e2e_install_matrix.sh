#!/usr/bin/env bash
# End-to-end install matrix (issue #175): one clean HOME, one harness.
#
#   runtime install A -> harness install -> mr doctor pass
#   corrupt an installed SKILL.md -> mr doctor fails, mr diagnose lists "corrupt"
#   mr repair --source A -> restored by digest, mr doctor pass
#   mr update --version B --source B --apply -> version B, mr doctor pass
#   mr rollback -> version A, mr doctor pass
#   mr uninstall --harness X -> no leftovers
#
# Usage:
#   test_e2e_install_matrix.sh --binaries DIR --payload-a DIR --payload-b DIR \
#     --harness grok-build|codex|opencode [--work DIR]
#
# `--binaries` holds `mr` (and `mr-mcp`); both payloads are release-shaped trees
# with `machineroom.lock`, A being the base version and B a newer one.
# Exit: 0 pass · 1 failure · 3 not_run (a real dependency is missing). A missing
# dependency is never reported as a pass.
set -euo pipefail

BINARIES=""
PAYLOAD_A=""
PAYLOAD_B=""
HARNESS=""
WORK=""

usage() {
  sed -n '2,18p' "$0"
}

value_of() {
  [ "$#" -ge 2 ] || {
    printf 'missing value for %s\n' "$1" >&2
    exit 2
  }
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --binaries)
      value_of "$@"
      BINARIES="$2"
      shift 2
      ;;
    --payload-a)
      value_of "$@"
      PAYLOAD_A="$2"
      shift 2
      ;;
    --payload-b)
      value_of "$@"
      PAYLOAD_B="$2"
      shift 2
      ;;
    --harness)
      value_of "$@"
      HARNESS="$2"
      shift 2
      ;;
    --work)
      value_of "$@"
      WORK="$2"
      shift 2
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      printf 'unknown argument: %s\n' "$1" >&2
      exit 2
      ;;
  esac
done

not_run() {
  printf 'not_run: %s\n' "$*" >&2
  exit 3
}

for tool in find grep sort sed head cat basename cp chmod mkdir mktemp rm sha256sum; do
  command -v "$tool" >/dev/null 2>&1 || not_run "missing required tool: $tool"
done

[ -n "$BINARIES" ] || not_run "missing --binaries"
[ -n "$PAYLOAD_A" ] || not_run "missing --payload-a"
[ -n "$PAYLOAD_B" ] || not_run "missing --payload-b"
[ -n "$HARNESS" ] || not_run "missing --harness"

case "$HARNESS" in
  grok-build | codex | opencode) ;;
  *)
    printf 'unsupported harness: %s (use grok-build|codex|opencode)\n' "$HARNESS" >&2
    exit 2
    ;;
esac

MR="$BINARIES/mr"
[ -x "$MR" ] || not_run "missing executable: $MR"
for payload in "$PAYLOAD_A" "$PAYLOAD_B"; do
  [ -f "$payload/package.json" ] || not_run "payload without package.json: $payload"
  [ -f "$payload/machineroom.lock" ] || not_run "payload without machineroom.lock: $payload"
done

version_of() {
  sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    "$1/package.json" | sed -n '1p'
}

VERSION_A="$(version_of "$PAYLOAD_A")"
VERSION_B="$(version_of "$PAYLOAD_B")"
[ -n "$VERSION_A" ] || not_run "cannot read the version of $PAYLOAD_A"
[ -n "$VERSION_B" ] || not_run "cannot read the version of $PAYLOAD_B"
[ "$VERSION_A" != "$VERSION_B" ] ||
  not_run "payloads A and B declare the same version ($VERSION_A)"

if [ -z "$WORK" ]; then
  WORK="$(mktemp -d)"
  CLEAN_WORK=1
else
  mkdir -p "$WORK"
  WORK="$(cd "$WORK" && pwd)"
  CLEAN_WORK=0
fi
cleanup() {
  if [ "$CLEAN_WORK" = 1 ]; then
    rm -rf "$WORK"
  fi
}
trap cleanup EXIT

# The whole matrix runs against this disposable HOME; never the caller's.
export HOME="$WORK/home"
export XDG_DATA_HOME="$WORK/data"
export XDG_CONFIG_HOME="$WORK/config"
export XDG_CACHE_HOME="$WORK/cache"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$WORK/repo"
# `mr` refuses any MR_CORE value; the native core is the only executor.
unset MR_CORE
cd "$WORK"

RUNTIME="$XDG_DATA_HOME/machineroom/current"
MANIFEST="$RUNTIME/.runtime-manifest.json"
REPO="$WORK/repo"
OUT="$WORK/last.json"
ERR="$WORK/last.err"

case "$HARNESS" in
  grok-build) TARGET="$REPO/.cursor" ;;
  codex) TARGET="$REPO/.agents" ;;
  opencode) TARGET="$REPO/.opencode" ;;
esac
INSTALL_MANIFEST="$TARGET/.machineroom-install.json"

DISTRO_LABEL="${E2E_DISTRO:-host}"
step() { printf '\n=== %s [%s/%s] ===\n' "$*" "$DISTRO_LABEL" "$HARNESS"; }
fail() {
  printf 'FAIL: %s\n' "$*" >&2
  printf -- '--- last stdout ---\n' >&2
  cat "$OUT" >&2 2>/dev/null || true
  printf -- '--- last stderr ---\n' >&2
  cat "$ERR" >&2 2>/dev/null || true
  exit 1
}

# run <label> <expected-exit> <command...>: fail-closed on any other status.
run() {
  local label="$1" expected="$2"
  shift 2
  printf '+ %s\n' "$*"
  set +e
  "$@" >"$OUT" 2>"$ERR"
  local rc=$?
  set -e
  if [ "$rc" -ne "$expected" ]; then
    printf 'FAIL: %s exited %s (expected %s)\n' "$label" "$rc" "$expected" >&2
    fail "$label"
  fi
  printf 'ok: %s (exit %s)\n' "$label" "$rc"
}

# expect <literal>: the last JSON output must contain the literal.
expect() {
  grep -qF -- "$1" "$OUT" || fail "missing $1 in the last report"
}

expect_not() {
  if grep -qF -- "$1" "$OUT"; then
    fail "unexpected $1 in the last report"
  fi
}

file_digest() {
  sha256sum "$1" | sed -n 's/^\([0-9a-f]\{64\}\).*/\1/p'
}

# --- 1. runtime A + harness -------------------------------------------------
step "install runtime $VERSION_A"
run "mr install --version $VERSION_A" 0 \
  "$MR" install --version "$VERSION_A" --source "$PAYLOAD_A" --allow-unauthenticated --json
expect '"status":"ok"'
[ -f "$MANIFEST" ] || fail "runtime manifest missing at $MANIFEST"
grep -qF "\"version\": \"$VERSION_A\"" "$MANIFEST" ||
  fail "runtime manifest does not declare $VERSION_A"

step "install harness $HARNESS"
run "mr install --harness $HARNESS" 0 \
  "$MR" install --harness "$HARNESS" --repo "$REPO" --json
expect '"status":"ok"'
[ -f "$INSTALL_MANIFEST" ] || fail "harness manifest missing at $INSTALL_MANIFEST"
if find "$TARGET/skills" -mindepth 1 -maxdepth 1 -type l | grep -q .; then
  fail "harness install created symlinks under $TARGET/skills"
fi

step "doctor passes on a clean install"
run "mr doctor --fast" 0 "$MR" doctor --fast --runtime "$RUNTIME" --json
expect '"outcome":"pass"'
run "mr doctor --harness $HARNESS" 0 \
  "$MR" doctor --harness "$HARNESS" --target "$REPO" --source "$RUNTIME" --full --json
expect '"outcome":"pass"'

# --- 2. corruption -> diagnose -> repair ------------------------------------
SKILL_DIR="$(find "$RUNTIME/skills" -mindepth 1 -maxdepth 1 -type d | sort | sed -n '1p')"
[ -n "$SKILL_DIR" ] || fail "the runtime has no installed skill packages"
[ -f "$SKILL_DIR/SKILL.md" ] || fail "missing SKILL.md under $SKILL_DIR"
SKILL_REL="skills/$(basename "$SKILL_DIR")/SKILL.md"
SKILL="$RUNTIME/$SKILL_REL"
PAYLOAD_SKILL="$PAYLOAD_A/$SKILL_REL"
HARNESS_SKILL="$TARGET/$SKILL_REL"
[ -f "$PAYLOAD_SKILL" ] || fail "payload A has no $SKILL_REL"
[ -f "$HARNESS_SKILL" ] || fail "harness install has no $SKILL_REL"
# Appending keeps the frontmatter parseable: the diagnosis must report a digest
# deviation, not a catalog error.
printf '\ncorrupted by the e2e matrix\n' >>"$SKILL"

step "doctor fails on the corrupted $SKILL_REL"
run "mr doctor --fast (corrupt)" 1 "$MR" doctor --fast --runtime "$RUNTIME" --json
expect '"outcome":"fail"'
run "mr doctor --harness $HARNESS (corrupt)" 1 \
  "$MR" doctor --harness "$HARNESS" --target "$REPO" --source "$RUNTIME" --full --json
expect '"outcome":"fail"'

step "diagnose lists the corruption"
run "mr diagnose" 1 \
  "$MR" diagnose --repo "$REPO" --harness "$HARNESS" --source "$PAYLOAD_A" --json
expect '"status":"corrupt"'
expect "\"path\":\"$SKILL_REL\""
expect "\"corrupt\":1"

step "repair restores the payload digest"
run "mr repair" 0 \
  "$MR" repair --repo "$REPO" --harness "$HARNESS" --source "$PAYLOAD_A" --json
expect '"status":"ok"'
expect "\"path\":\"$SKILL_REL\",\"action\":\"restored\""
EXPECTED_DIGEST="$(file_digest "$PAYLOAD_SKILL")"
[ -n "$EXPECTED_DIGEST" ] || fail "cannot hash $PAYLOAD_SKILL"
[ "$(file_digest "$SKILL")" = "$EXPECTED_DIGEST" ] ||
  fail "repair did not restore $SKILL_REL by digest"
[ "$(file_digest "$HARNESS_SKILL")" = "$EXPECTED_DIGEST" ] ||
  fail "repair propagated the corrupted runtime into the harness copy"

step "doctor and verify pass after repair"
run "mr doctor --fast (repaired)" 0 "$MR" doctor --fast --runtime "$RUNTIME" --json
expect '"outcome":"pass"'
run "mr doctor --harness $HARNESS (repaired)" 0 \
  "$MR" doctor --harness "$HARNESS" --target "$REPO" --source "$RUNTIME" --full --json
expect '"outcome":"pass"'
run "mr verify" 0 \
  "$MR" verify --repo "$REPO" --harness "$HARNESS" --source "$PAYLOAD_A" --json
expect '"outcome":"pass"'

# --- 3. offline update A -> B ----------------------------------------------
step "update to $VERSION_B from the local payload"
run "mr update --version $VERSION_B --apply" 0 \
  "$MR" update --version "$VERSION_B" --source "$PAYLOAD_B" --allow-unauthenticated --apply --json
expect '"outcome":"applied"'
expect "\"to\":\"$VERSION_B\""
grep -qF "\"version\": \"$VERSION_B\"" "$MANIFEST" ||
  fail "runtime manifest still does not declare $VERSION_B"
run "mr doctor --fast ($VERSION_B)" 0 "$MR" doctor --fast --runtime "$RUNTIME" --json
expect '"outcome":"pass"'
run "mr doctor --harness $HARNESS ($VERSION_B)" 0 \
  "$MR" doctor --harness "$HARNESS" --target "$REPO" --source "$RUNTIME" --full --json
expect '"outcome":"pass"'

# --- 4. rollback A ---------------------------------------------------------
step "rollback to $VERSION_A"
run "mr rollback" 0 "$MR" rollback --runtime "$RUNTIME" --json
expect '"status":"ok"'
expect "\"version\":\"$VERSION_A\""
grep -qF "\"version\": \"$VERSION_A\"" "$MANIFEST" ||
  fail "rollback did not restore the $VERSION_A runtime manifest"
run "mr doctor --fast (rolled back)" 0 "$MR" doctor --fast --runtime "$RUNTIME" --json
expect '"outcome":"pass"'
run "mr doctor --harness $HARNESS (rolled back)" 0 \
  "$MR" doctor --harness "$HARNESS" --target "$REPO" --source "$RUNTIME" --full --json
expect '"outcome":"pass"'

# --- 5. uninstall without leftovers ---------------------------------------
step "uninstall harness $HARNESS"
run "mr uninstall --harness $HARNESS" 0 \
  "$MR" uninstall --harness "$HARNESS" --repo "$REPO" --json
expect '"status":"ok"'
[ ! -e "$INSTALL_MANIFEST" ] || fail "uninstall kept $INSTALL_MANIFEST"
if [ -d "$TARGET" ]; then
  LEFTOVER="$(find "$TARGET" -mindepth 1 -type f | sed -n '1p')"
  [ -z "$LEFTOVER" ] || fail "uninstall left $LEFTOVER behind"
  STAGE="$(find "$TARGET" -mindepth 1 -name '.machineroom-*' | sed -n '1p')"
  [ -z "$STAGE" ] || fail "uninstall left staging residue: $STAGE"
fi
[ -d "$RUNTIME" ] || fail "harness uninstall removed the shared runtime"

printf '\nE2E_INSTALL_MATRIX: PASS distro=%s harness=%s A=%s B=%s\n' \
  "$DISTRO_LABEL" "$HARNESS" "$VERSION_A" "$VERSION_B"
