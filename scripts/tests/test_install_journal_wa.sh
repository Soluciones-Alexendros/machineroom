#!/bin/bash
# V31–V33 ported to the native adapter: a failed materialization leaves no
# partial tree and the write-ahead journal is consumed, foreign files survive,
# and dry-run writes nothing.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if [ -z "${MR_BIN:-}" ]; then
  export MR_BIN="$ROOT/runtime/target/debug/mr"
  if ! command -v cargo >/dev/null 2>&1; then
    echo "not_run: native mr binary missing and cargo unavailable" >&2
    exit 3
  fi
  cargo build --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null
fi
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
export HOME="$TMP/home"
export XDG_CONFIG_HOME="$TMP/home/.config"
mkdir -p "$HOME" "$XDG_CONFIG_HOME"
RUNTIME="$HOME/.machineroom"
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")
python3 - "$ROOT" "$RUNTIME" "$VERSION" <<'PY'
import hashlib, json, shutil, sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]) / "tools"))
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

# --- V31: failure before the swap leaves no partial tree ---
BROKEN="$TMP/broken"
mkdir -p "$BROKEN/.agents"
: >"$BROKEN/.agents/skills"
set +e
"$MR_BIN" install --harness codex --repo "$BROKEN" --runtime "$RUNTIME" --json >"$TMP/broken.json" 2>"$TMP/broken.err"
rc=$?
set -e
if [ "$rc" -eq 0 ]; then
  echo "FAIL: expected non-zero when the skills path is a file"
  exit 1
fi
test ! -f "$BROKEN/.agents/.machineroom-install.json"
test ! -f "$BROKEN/.agents/.machineroom-install-journal.json"
if find "$BROKEN/.agents" -maxdepth 1 -name '.machineroom-stage-*' | grep -q .; then
  echo "FAIL: staging leftovers after failed install"; ls -la "$BROKEN/.agents"; exit 1
fi
if find "$BROKEN/.agents" -maxdepth 2 -name '.machineroom-skill.json' | grep -q .; then
  echo "FAIL: partial skill installed"; exit 1
fi
echo "V31 OK: no partial tree after a failed materialization (rc=$rc)"

# --- V32: successful install then foreign preserved ---
OK="$TMP/ok"
mkdir -p "$OK/.agents/skills/foreign"
echo keep >"$OK/.agents/skills/foreign/x"
"$MR_BIN" install --harness codex --repo "$OK" --runtime "$RUNTIME" --json >/dev/null
test -f "$OK/.agents/skills/project-status/SKILL.md"
test "$(cat "$OK/.agents/skills/foreign/x")" = "keep"
"$MR_BIN" uninstall --harness codex --repo "$OK" --json >/dev/null
test "$(cat "$OK/.agents/skills/foreign/x")" = "keep"
echo "V32 OK: foreign preserved"

# --- V33: dry-run writes nothing ---
MISS="$TMP/miss"
"$MR_BIN" install --harness grok-build --repo "$MISS" --runtime "$RUNTIME" --dry-run --json >/dev/null
test ! -e "$MISS"
echo "V33 dry-run OK"

# --- Journal replay: a leftover journal is consumed by the next install ---
REPLAY="$TMP/replay"
mkdir -p "$REPLAY/.agents/skills/project-status"
printf '%s\n' '{"schema_version": 1, "entries": [{"dest": "skills/project-status"}]}' \
  >"$REPLAY/.agents/.machineroom-install-journal.json"
"$MR_BIN" install --harness codex --repo "$REPLAY" --runtime "$RUNTIME" --json >/dev/null
test ! -f "$REPLAY/.agents/.machineroom-install-journal.json"
test -f "$REPLAY/.agents/skills/project-status/.machineroom-skill.json"
echo "Journal replay OK"

echo "install journal WA tests PASS"
