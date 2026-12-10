#!/usr/bin/env bash
# Native bootstrap lane: release-shaped fixture with the real `mr` binary.
#
# Covers the v10.1.6 post-release smoke regression (#179): bootstrap must call
# `mr validate --release` + `mr install --source`, then link the harness with the
# bundled Python installer when python3+uv exist, and report not_run (exit 3)
# when they do not. No network: `gh` is faked.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(git -C "$ROOT" show HEAD:package.json | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])')
TMP=$(mktemp -d /tmp/machineroom-bootstrap-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT

if ! command -v cargo >/dev/null 2>&1; then
  echo "not_run: cargo not found — skipping native bootstrap lane"
  exit 3
fi

# Guards: bootstrap must not use the pre-v10.2 mr contract.
if grep -q 'release verify' "$ROOT/scripts/bootstrap.sh"; then
  echo "FAIL: bootstrap still calls the nonexistent 'mr release verify'" >&2
  exit 1
fi
if grep -q 'installer_cli.py\|harness/installer.py' "$ROOT/scripts/bootstrap.sh"; then
  echo "FAIL: bootstrap still invokes the Python installer" >&2
  exit 1
fi
if ! grep -q 'bin/mr" install --harness "$HARNESS"' "$ROOT/scripts/bootstrap.sh"; then
  echo "FAIL: bootstrap does not materialize the harness through mr install --harness" >&2
  exit 1
fi

echo "Building mr for the native lane"
cargo build --release --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null 2>&1
MR_BIN="$ROOT/runtime/target/release/mr"
MR_MCP="$ROOT/runtime/target/release/mr-mcp"
test -x "$MR_BIN" && test -x "$MR_MCP"

STAGE="$TMP/stage/machineroom-${VERSION}"
mkdir -p "$TMP/stage" "$TMP/release" "$TMP/bin" "$TMP/home"
git -C "$ROOT" archive --format=tar --prefix="machineroom-${VERSION}/" -o "$TMP/machineroom-${VERSION}.tar" HEAD
tar -x -C "$TMP/stage" -f "$TMP/machineroom-${VERSION}.tar"
mkdir -p "$STAGE/bin"
cp "$MR_BIN" "$STAGE/bin/mr"
cp "$MR_MCP" "$STAGE/bin/mr-mcp"
tar --append --file "$TMP/machineroom-${VERSION}.tar" -C "$TMP/stage" \
  --owner=0 --group=0 --numeric-owner "machineroom-${VERSION}/bin"
PYTHONPATH="$STAGE/tools" python3 -m harness.bootstrap "$TMP/machineroom-${VERSION}.tar" "$VERSION" --append-lock
gzip -n "$TMP/machineroom-${VERSION}.tar"
mv "$TMP/machineroom-${VERSION}.tar.gz" "$TMP/release/"
(cd "$TMP/release" && sha256sum "machineroom-${VERSION}.tar.gz" > SHA256SUMS)

cat >"$TMP/bin/gh" <<'SH'
#!/bin/sh
case "$1 $2" in
  "release download")
    shift 2
    dir=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --dir) dir="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    cp "$MR_FIXTURE_RELEASE_DIR"/* "$dir"/
    ;;
  "attestation verify") ;;
  *) exit 2 ;;
esac
SH
chmod +x "$TMP/bin/gh"

export MR_FIXTURE_RELEASE_DIR="$TMP/release"
export MR_BOOTSTRAP_REPOSITORY="fixture/machineroom"
UV_PYTHON=$(python3 -c 'import sys; print(sys._base_executable)')
export UV_PYTHON
export UV_CACHE_DIR="$TMP/uvcache"

# 1. Positive: real mr installs the runtime; Python links the harness.
HOME="$TMP/home" XDG_DATA_HOME="$TMP/data" PATH="$TMP/bin:$PATH" \
  bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness codex \
  --target "$TMP/project" --json >"$TMP/install.json"
python3 - "$TMP/install.json" <<'PY'
import json, sys
result = json.load(open(sys.argv[1]))
assert result["status"] == "installed", result
assert result.get("doctor") == "pass", result
print("native bootstrap + verify: PASS")
PY
test -d "$TMP/project/.agents/skills/project-status"
test -r "$TMP/project/.agents/skills/project-status/SKILL.md"
test -f "$TMP/project/.agents/skills/project-status/.machineroom-skill.json"
test -f "$TMP/project/.agents/.machineroom-install.json"

# 2. No python3/uv on PATH still installs the harness natively (closes #179).
NOPATH="$TMP/nopath"
mkdir -p "$NOPATH" "$TMP/home2"
for tool in bash realpath mktemp chmod rm mkdir dirname cat awk grep sed tar sha256sum gzip ln cp; do
  resolved=$(command -v "$tool") && ln -s "$resolved" "$NOPATH/$tool"
done
cp "$TMP/bin/gh" "$NOPATH/gh"
HOME="$TMP/home2" XDG_DATA_HOME="$TMP/data2" PATH="$NOPATH" \
  bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness codex \
  --target "$TMP/project2" --json >"$TMP/no-python.json" 2>"$TMP/no-python.err"
if PATH="$NOPATH" command -v python3 >/dev/null 2>&1; then
  echo "FAIL: python3 leaked into the restricted PATH" >&2; exit 1
fi
python3 - "$TMP/no-python.json" <<'PY'
import json, sys
result = json.load(open(sys.argv[1]))
assert result["status"] == "installed" and result["doctor"] == "pass", result
print("native bootstrap without python3/uv: PASS")
PY
test -f "$TMP/project2/.agents/skills/project-status/SKILL.md"
test -f "$TMP/project2/.agents/.machineroom-install.json"

echo "bootstrap native tests OK"
