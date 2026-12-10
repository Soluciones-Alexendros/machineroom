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
if grep -Eq 'mr" install .*--harness' "$ROOT/scripts/bootstrap.sh"; then
  echo "FAIL: bootstrap still passes --harness to 'mr install'" >&2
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

cat >"$TMP/bin/gh" <<'PY'
#!/usr/bin/env python3
import os, shutil, sys
from pathlib import Path
args = sys.argv[1:]
if args[:2] == ["release", "download"]:
    destination = Path(args[args.index("--dir") + 1])
    for source in Path(os.environ["MR_FIXTURE_RELEASE_DIR"]).iterdir():
        if source.is_file():
            shutil.copyfile(source, destination / source.name)
    raise SystemExit(0)
if args[:2] == ["attestation", "verify"]:
    raise SystemExit(0)
raise SystemExit(2)
PY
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
test -L "$TMP/project/.agents/skills/project-status"
test -r "$TMP/project/.agents/skills/project-status/SKILL.md"

# 2. Negative: no uv on PATH => not_run (exit 3), never exit 2 for a missing contract.
NOPATH="$TMP/nopath"
mkdir -p "$NOPATH" "$TMP/home2"
for tool in bash realpath mktemp chmod rm mkdir dirname cat awk grep sed tar sha256sum python3 gzip ln; do
  resolved=$(command -v "$tool") && ln -s "$resolved" "$NOPATH/$tool"
done
cp "$TMP/bin/gh" "$NOPATH/gh"
rc=0
HOME="$TMP/home2" XDG_DATA_HOME="$TMP/data2" PATH="$NOPATH" \
  bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness codex \
  --target "$TMP/project2" --json >"$TMP/notrun.json" 2>"$TMP/notrun.err" || rc=$?
test "$rc" = 3 || { echo "FAIL: expected exit 3 without uv, got $rc" >&2; cat "$TMP/notrun.err" >&2; exit 1; }
grep -q 'not_run' "$TMP/notrun.err"
python3 - "$TMP/notrun.json" <<'PY'
import json, sys
result = json.load(open(sys.argv[1]))
assert result["status"] == "not_run", result
print("native bootstrap without uv: not_run (exit 3)")
PY

echo "bootstrap native tests OK"
