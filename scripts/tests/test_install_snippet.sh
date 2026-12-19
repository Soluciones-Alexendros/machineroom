#!/usr/bin/env bash
# N1/N15 regression: the documented one-command install never runs code from an
# unverified archive. The block is extracted from docs/install.md and run with the
# real `mr` against a local release fixture served by a fake `gh` (no network).
#
# Cases:
#   1. tampered archive (SHA256SUMS mismatch)       -> fails, archive's bin/mr never runs
#   2. forged archive + forged SHA256SUMS,
#      attestation rejected                          -> fails, archive's bin/mr never runs
#   3. authentic release                             -> runtime + harness installed and
#                                                       verified; a rerun is idempotent
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
SIGNER="Soluciones-Alexendros/machineroom/.github/workflows/release.yml"

for dependency in cargo git python3 sha256sum tar strip; do
  if ! command -v "$dependency" >/dev/null 2>&1; then
    echo "not_run: required dependency not found: $dependency" >&2
    exit 3
  fi
done

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
VERSION=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")

if [[ -z "${MR_BIN:-}" ]]; then
  cargo build --locked --quiet --manifest-path "$ROOT/runtime/Cargo.toml" --bins
  MR_BIN="$ROOT/runtime/target/debug/mr"
fi
MR_MCP_BIN="${MR_MCP_BIN:-$(dirname "$MR_BIN")/mr-mcp}"
if [[ ! -x "$MR_MCP_BIN" ]]; then
  # run-validation.sh builds only `mr`; the payload also ships `mr-mcp`.
  cargo build --locked --quiet --manifest-path "$ROOT/runtime/Cargo.toml" --bin mr-mcp
  MR_MCP_BIN="$ROOT/runtime/target/debug/mr-mcp"
fi

# --- release fixtures ---------------------------------------------------------
stage() {
  local root=$1
  mkdir -p "$root/machineroom-$VERSION/bin"
  git -C "$ROOT" archive HEAD | tar -x -C "$root/machineroom-$VERSION"
  install -m 0755 "$MR_BIN" "$root/machineroom-$VERSION/bin/mr"
  install -m 0755 "$MR_MCP_BIN" "$root/machineroom-$VERSION/bin/mr-mcp"
  # Debug builds with regex exceed the 100 MiB extract cap; a release archive is stripped.
  strip --strip-all "$root/machineroom-$VERSION/bin/mr" "$root/machineroom-$VERSION/bin/mr-mcp"
}
pack() {
  local root=$1 assets=$2
  PYTHONPATH="$ROOT/tools" python3 -c \
    'import sys; from pathlib import Path; from harness.bootstrap import write_release_lock; write_release_lock(Path(sys.argv[1]))' \
    "$root/machineroom-$VERSION"
  mkdir -p "$assets"
  tar -czf "$assets/machineroom-$VERSION.tar.gz" -C "$root" "machineroom-$VERSION"
}
sums() {
  (cd "$1" && sha256sum "machineroom-$VERSION.tar.gz" >SHA256SUMS)
}

stage "$TMP/good"
pack "$TMP/good" "$TMP/assets/good"
sums "$TMP/assets/good"

# The forged release ships a bin/mr that only leaves a marker: if it ever runs,
# the documented block executed unverified code.
stage "$TMP/evil"
printf '#!/bin/sh\ntouch "%s"\n' "$TMP/evil-ran" >"$TMP/evil/machineroom-$VERSION/bin/mr"
pack "$TMP/evil" "$TMP/assets/evil"

mkdir -p "$TMP/assets/tampered"
cp "$TMP/assets/evil/machineroom-$VERSION.tar.gz" "$TMP/assets/tampered/"
cp "$TMP/assets/good/SHA256SUMS" "$TMP/assets/tampered/"

mkdir -p "$TMP/assets/forged"
cp "$TMP/assets/evil/machineroom-$VERSION.tar.gz" "$TMP/assets/forged/"
sums "$TMP/assets/forged"

# --- fake gh --------------------------------------------------------------------
mkdir -p "$TMP/fakebin"
cat >"$TMP/fakebin/gh" <<'GH'
#!/usr/bin/env bash
set -euo pipefail
case "${1:-} ${2:-}" in
  "release view") printf 'v%s\n' "$FAKE_VERSION" ;;
  "release list") printf 'v%s\n' "$FAKE_VERSION" ;;
  "release download")
    dir=""
    while [[ $# -gt 0 ]]; do
      if [[ "$1" == --dir ]]; then dir=$2; fi
      shift
    done
    cp "$FAKE_ASSETS/machineroom-$FAKE_VERSION.tar.gz" "$FAKE_ASSETS/SHA256SUMS" "$dir/"
    ;;
  "attestation verify")
    printf '%s\n' "$*" >>"$FAKE_LOG"
    [[ "$*" == *"--signer-workflow $FAKE_SIGNER"* ]] || exit 1
    [[ "$FAKE_ATTEST" == ok ]]
    ;;
  *) echo "fake gh: unsupported: $*" >&2; exit 3 ;;
esac
GH
chmod 0755 "$TMP/fakebin/gh"

run_block() {
  local assets=$1 attest=$2 home=$3
  shift 3
  mkdir -p "$home"
  env -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u MR_BOOTSTRAP_REPOSITORY -u MR_GH_BIN \
    HOME="$home" PATH="$TMP/fakebin:$PATH" TMPDIR="$TMP" \
    FAKE_VERSION="$VERSION" FAKE_ASSETS="$assets" FAKE_ATTEST="$attest" \
    FAKE_LOG="$TMP/attestation.log" FAKE_SIGNER="$SIGNER" \
    bash "$ROOT/scripts/tests/install_snippet.sh" "$@" --harness codex --repo "$home/Work/mi-proyecto"
}

expect_refused() {
  local name=$1 assets=$2 attest=$3
  rm -f "$TMP/evil-ran"
  if run_block "$assets" "$attest" "$TMP/home-$name" >"$TMP/$name.log" 2>&1; then
    cat "$TMP/$name.log" >&2
    echo "FAIL: $name: the install block succeeded" >&2
    exit 1
  fi
  if [[ -e "$TMP/evil-ran" ]]; then
    echo "FAIL: $name: bin/mr from an unverified archive was executed" >&2
    exit 1
  fi
  if [[ -e "$TMP/home-$name/.local/share/machineroom" ]]; then
    echo "FAIL: $name: runtime state was written" >&2
    exit 1
  fi
  echo "$name: refused before running the archive: PASS"
}

: >"$TMP/attestation.log"
expect_refused tampered "$TMP/assets/tampered" ok
if [[ -s "$TMP/attestation.log" ]]; then
  echo "FAIL: tampered: attestation ran after a checksum mismatch" >&2
  exit 1
fi
expect_refused forged "$TMP/assets/forged" reject
grep -q "attestation verify" "$TMP/attestation.log"

HOME_OK="$TMP/home-ok"
for attempt in first rerun; do
  # The rerun pins the version as the post-release smoke does (--version).
  pin=()
  if [[ "$attempt" == rerun ]]; then pin=(--version "$VERSION"); fi
  if ! run_block "$TMP/assets/good" ok "$HOME_OK" "${pin[@]}" >"$TMP/ok-$attempt.log" 2>&1; then
    cat "$TMP/ok-$attempt.log" >&2
    echo "FAIL: authentic release ($attempt) was not installed" >&2
    exit 1
  fi
done
python3 - "$HOME_OK" "$VERSION" <<'PY'
import json, sys
from pathlib import Path

home, version = Path(sys.argv[1]), sys.argv[2]
manifest = json.loads((home / ".local/share/machineroom/current/.runtime-manifest.json").read_text())
assert manifest["version"] == version, manifest["version"]
assert manifest["verified"]["source"] == "release", manifest["verified"]
assert manifest["origin"] == f"release:{version}", manifest["origin"]
assert (home / "Work/mi-proyecto/.agents/.machineroom-install.json").is_file()
PY
echo "authentic release: installed, verified and idempotent: PASS"
echo "test_install_snippet: PASS"
