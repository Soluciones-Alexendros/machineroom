# Shared helpers for the bats suites. Every test works on a copy or a fake tree
# under BATS_TEST_TMPDIR and sees only the tools it stubs or links explicitly.
bats_require_minimum_version 1.7.0

# The caller's switches must not decide the result: CI runs with MR_PREFLIGHT_SKIP=1.
unset MR_PREFLIGHT_SKIP MR_SMOKE_FIXTURE MR_ALLOW_SUDO ARCHIFY_DIR
unset RED RATCHET NO_LLVM HEAD_SHA # read by the stubs

ROOT=$(cd "$BATS_TEST_DIRNAME/../../.." && pwd)

# link_tools TOOL...: real tools that a script run through `isolated` can see.
link_tools() {
  local tool source
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  for tool in "$@"; do
    # System tools first: a wrapper on the caller's PATH may need the rest of it.
    source=$(command -pv "$tool" || command -v "$tool") || { echo "missing tool: $tool" >&2; return 1; }
    ln -sf "$source" "$BATS_TEST_TMPDIR/bin/$tool"
  done
}

# isolated COMMAND...: run with only the linked tools and the stubs on PATH.
isolated() { PATH="$BATS_TEST_TMPDIR/bin" "$@"; }

# called / not_called PATTERN: what the stubs were asked to run. A bare `! grep`
# would not fail the test, because bash exempts negated commands from errexit.
called() { grep -qE -- "$1" "$CALLS" || { echo "not called: $1"; cat "$CALLS"; return 1; }; }
not_called() { if grep -E -- "$1" "$CALLS" 2>/dev/null; then echo "unexpected call: $1"; return 1; fi; }

# stub NAME BODY: fake command that logs its arguments to $CALLS.
CALLS="${BATS_TEST_TMPDIR:-}/calls"
stub() {
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  rm -f "$BATS_TEST_TMPDIR/bin/$1"
  {
    echo '#!/bin/bash'
    printf 'echo "%s $*" >> %q\n' "$1" "$CALLS"
    echo "$2"
  } > "$BATS_TEST_TMPDIR/bin/$1"
  chmod +x "$BATS_TEST_TMPDIR/bin/$1"
}

# copy_script PATH: copy a product script into a fake repo that keeps its layout.
copy_script() {
  FAKE="$BATS_TEST_TMPDIR/repo"
  mkdir -p "$FAKE/$(dirname "$1")"
  cp "$ROOT/$1" "$FAKE/$1"
}

has() { [[ "$output" == *"$1"* ]] || { printf 'missing: %s\noutput:\n%s\n' "$1" "$output"; return 1; }; }
lacks() { [[ "$output" != *"$1"* ]] || { printf 'unexpected: %s\noutput:\n%s\n' "$1" "$output"; return 1; }; }
