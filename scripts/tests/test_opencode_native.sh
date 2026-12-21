#!/usr/bin/env bash
# Native OpenCode level B on a temporary project. Level A is the static
# symlink gate; B requires a real OpenCode V2 binary and an explicit opt-in.
# Exit 3 means blocked/not_run, never PASS.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export PATH="${HOME}/.local/bin:${PATH}"

if ! command -v opencode >/dev/null 2>&1; then
  echo "blocked: opencode binary not on PATH" >&2
  exit 3
fi

TMP=$(mktemp -d /tmp/machineroom-opencode-native-XXXXXX)
cleanup() {
  if [ -n "${SERVER_PID:-}" ]; then
    kill "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -rf "$TMP"
}
trap cleanup EXIT
mkdir -p "$TMP/project" "$TMP/home" "$TMP/xdg" "$TMP/run"
export HOME="$TMP/home"
export XDG_DATA_HOME="$TMP/data"
export XDG_CACHE_HOME="$TMP/cache"
export XDG_STATE_HOME="$TMP/state"
export XDG_CONFIG_HOME="$TMP/xdg"
export XDG_RUNTIME_DIR="$TMP/run"

if ! VERSION=$(opencode --version); then
  echo "blocked: OpenCode version unavailable in isolated environment" >&2
  exit 3
fi
echo "opencode --version → ${VERSION}"
if ! printf '%s' "$VERSION" | grep -Eq 'v?2\.[0-9]+'; then
  echo "blocked: OpenCode V2 required (V1 config differs): ${VERSION}" >&2
  exit 3
fi
if [ "${MR_OPENCODE_NATIVE_OPT_IN:-0}" != "1" ]; then
  echo "not_run: MR_OPENCODE_NATIVE_OPT_IN=1 required" >&2
  exit 3
fi

# The native adapter materializes the catalog from a runtime fixture.
if ! command -v cargo >/dev/null 2>&1; then
  echo "blocked: cargo not on PATH for the native installer" >&2
  exit 3
fi
PKG_VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")
MR_BIN="$ROOT/runtime/target/debug/mr"
if [ ! -x "$MR_BIN" ]; then
  cargo build --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null
fi
RELEASE="$HOME/.machineroom"
PYTHONPATH="$ROOT/tools" python3 - "$ROOT" "$RELEASE" "$PKG_VERSION" <<'PY'
import hashlib, json, shutil, sys
from pathlib import Path
from harness.installer import RUNTIME_PAYLOAD_DIRS, RUNTIME_PAYLOAD_FILES
root, runtime, version = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
runtime.mkdir(parents=True)
for relative in RUNTIME_PAYLOAD_DIRS:
    shutil.copytree(root / relative, runtime / relative, symlinks=False)
for relative in RUNTIME_PAYLOAD_FILES:
    target = runtime / relative
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(root / relative, target)
digest = hashlib.sha256()
paths = [p for p in runtime.rglob("*") if p.is_file() and p.name != ".runtime-manifest.json"]
for path in sorted(paths, key=lambda item: tuple(item.relative_to(runtime).parts)):
    digest.update(str(path.relative_to(runtime)).encode())
    digest.update(b"\0")
    digest.update(path.read_bytes())
    digest.update(b"\0")
files = {
    str(path.relative_to(runtime)): {"sha256": hashlib.sha256(path.read_bytes()).hexdigest(), "mode": path.stat().st_mode & 0o7777}
    for path in paths
}
(runtime / ".runtime-manifest.json").write_text(
    json.dumps({
        "schema_version": 1, "version": version, "digest": digest.hexdigest(),
        "origin": "fixture", "files": files,
    }) + "\n"
)
PY

"$MR_BIN" install --harness opencode --repo "$TMP/project" --runtime "$RELEASE" --json >"$TMP/install.json"
python3 - "$TMP/install.json" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
assert data["harnesses"]["opencode"]["harness"] == "opencode", data
assert data["harnesses"]["opencode"]["installed"] == 18, data
assert data["status"] == "ok", data
print("OpenCode A install:", data["harnesses"]["opencode"]["installed"], "skills")
PY

DOCTOR="$MR_BIN doctor --source $ROOT"

$DOCTOR --harness opencode --target "$TMP/project" --json >"$TMP/static.json"
python3 - "$TMP/static.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["opencode-skill-links"]["outcome"] == "pass", by_id
assert by_id["opencode-source-collision"]["outcome"] == "pass", by_id
assert report["outcome"] == "pass", report
print("OpenCode A static:", by_id["opencode-skill-links"]["detail"])
PY

PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
git -C "$TMP/project" init -q
export MR_OPENCODE_NATIVE_SERVER="http://127.0.0.1:$PORT"
export OPENCODE_PASSWORD
OPENCODE_PASSWORD=$(python3 -c 'import secrets; print(secrets.token_hex(24))')
(cd "$TMP/project" && exec opencode serve --hostname 127.0.0.1 --port "$PORT") >"$TMP/serve.log" 2>&1 &
SERVER_PID=$!
# Give the private service time to initialize the requested project catalog.
for _ in 1 2 3 4 5; do
  if ! kill -0 "$SERVER_PID" 2>/dev/null; then
    echo "blocked: failed to start the isolated OpenCode server" >&2
    exit 3
  fi
  if opencode --server "$MR_OPENCODE_NATIVE_SERVER" api get /api/skill --param "location[directory]=$TMP/project" >"$TMP/warmup.json" 2>/dev/null \
      && python3 -c 'import json,sys; raise SystemExit(not any(s.get("id") == "role-linux" for s in json.load(open(sys.argv[1]))["data"]))' "$TMP/warmup.json"; then
    break
  fi
  sleep 1
done

set +e
$DOCTOR --harness opencode --target "$TMP/project" --native --json >"$TMP/native.json"
native_rc=$?
set -e
echo "doctor --native exit=${native_rc}"
python3 - "$TMP/native.json" "$native_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["opencode-skill-links"]["outcome"] == "pass", by_id
assert by_id["opencode-native-discovery"]["outcome"] == "pass", by_id
assert report["capabilities"].get("B") == "pass", report
assert int(sys.argv[2]) == 0, sys.argv[2]
print("OpenCode B native:", by_id["opencode-native-discovery"]["detail"])
PY

# The ids must resolve to the links we installed, not to a foreign catalog.
(
  cd "$TMP/project"
  opencode --server "$MR_OPENCODE_NATIVE_SERVER" api get /api/skill --param "location[directory]=$TMP/project" >"$TMP/skills-api.json"
)
python3 - "$TMP/skills-api.json" "$ROOT/skills" "$TMP/project/.opencode/skills" <<'PY'
import json, sys
from pathlib import Path

payload = json.load(open(sys.argv[1], encoding="utf-8"))
data = payload.get("data") or []
by_id = {entry["id"]: entry for entry in data if isinstance(entry, dict) and "id" in entry}
expected = {skill.parent.name for skill in Path(sys.argv[2]).glob("*/SKILL.md")}
missing = sorted(expected - set(by_id))
assert not missing, missing
for skill_id in expected:
    source = Path(sys.argv[3]) / skill_id / "SKILL.md"
    assert Path(by_id[skill_id]["path"]).resolve() == source.resolve(), skill_id
print(f"OpenCode skill API lists {len(expected)} catalog IDs from the installed runtime")
PY

# Without opt-in B is not_run (exit 3), never PASS.
set +e
env -u MR_OPENCODE_NATIVE_OPT_IN $DOCTOR --harness opencode \
  --target "$TMP/project" --native --json >"$TMP/native-no-optin.json"
no_optin_rc=$?
set -e
python3 - "$TMP/native-no-optin.json" "$no_optin_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["opencode-native-discovery"]["outcome"] == "not_run", by_id
assert int(sys.argv[2]) == 3, sys.argv[2]
print("OpenCode B without opt-in: not_run")
PY

# A broken link must fail level A even when --native is requested.
rm -rf "$TMP/project/.opencode/skills/role-linux"
set +e
$DOCTOR --harness opencode --target "$TMP/project" --json >"$TMP/static-broken.json"
broken_rc=$?
set -e
python3 - "$TMP/static-broken.json" "$broken_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["opencode-skill-links"]["outcome"] == "fail", by_id
assert int(sys.argv[2]) == 1, sys.argv[2]
print("OpenCode A broken link: fail")
PY

set +e
MR_OPENCODE_NATIVE_OPT_IN=1 $DOCTOR --harness opencode --target "$TMP/project" --native --json \
  >"$TMP/native-broken.json"
native_broken_rc=$?
set -e
python3 - "$TMP/native-broken.json" "$native_broken_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["opencode-skill-links"]["outcome"] == "fail", by_id
assert int(sys.argv[2]) == 1, sys.argv[2]
print("OpenCode A+B with broken link: fail (links not skipped)")
PY

echo "OpenCode native A/B tests OK"
