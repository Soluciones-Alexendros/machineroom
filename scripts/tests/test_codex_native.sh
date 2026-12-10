#!/usr/bin/env bash
# Codex App Server discovery from a release-shaped fixture outside the checkout.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if ! command -v codex >/dev/null 2>&1; then
  echo "not_run: codex binary not on PATH" >&2
  exit 3
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "not_run: cargo not on PATH for the native installer" >&2
  exit 3
fi

TMP=$(mktemp -d /tmp/machineroom-codex-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/project" "$TMP/home/.codex"
export HOME="$TMP/home" CODEX_HOME="$TMP/home/.codex"
export XDG_DATA_HOME="$TMP/data" XDG_CONFIG_HOME="$TMP/config"
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")
MR_BIN="$ROOT/runtime/target/debug/mr"
if [ ! -x "$MR_BIN" ]; then
  cargo build --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null
fi
RUNTIME="$HOME/.machineroom"
PYTHONPATH="$ROOT/tools" python3 - "$ROOT" "$RUNTIME" "$VERSION" <<'PY'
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
"$MR_BIN" install --harness codex --repo "$TMP/project" --runtime "$RUNTIME" --json >/dev/null
"$MR_BIN" doctor --harness codex --target "$TMP/project" --source "$ROOT" --native --json >"$TMP/doctor.json"
python3 - "$TMP/doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {check["id"]: check for check in report["checks"]}
native = by_id["codex-native-discovery"]
print(f"Codex discovery: {native['outcome']} · {native['detail']}")
raise SystemExit({"pass": 0, "not_run": 3, "blocked": 3}.get(native["outcome"], 1))
PY
