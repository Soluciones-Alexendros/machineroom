#!/bin/bash
# Grok Build native discovery (level B): grok inspect must list the catalog.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if ! command -v grok >/dev/null 2>&1; then
  echo "blocked: grok binary not on PATH" >&2
  exit 3
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "blocked: cargo not on PATH for the native installer" >&2
  exit 3
fi
TMP=$(mktemp -d /tmp/machineroom-grok-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
HOME_DIR="$TMP/home"
PROJECT="$TMP/project"
RUNTIME="$HOME_DIR/.machineroom"
mkdir -p "$HOME_DIR" "$PROJECT"
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")
MR_BIN="$ROOT/runtime/target/debug/mr"
if [ ! -x "$MR_BIN" ]; then
  cargo build --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null
fi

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

HOME="$HOME_DIR" "$MR_BIN" install --harness grok-build --user --runtime "$RUNTIME" --json >"$TMP/install.json"

# The user-scope fixture isolates Grok discovery from the host account and project trust.
HOME="$HOME_DIR" XDG_CONFIG_HOME="$HOME_DIR/.config" PYTHONPATH="$ROOT/tools" python3 - "$PROJECT" "$ROOT" <<'PY'
import os
import sys
from pathlib import Path

catalog = Path(sys.argv[2])
from harness.grok import grok_discovery_check

project = Path(sys.argv[1])
expected = {p.name for p in (catalog / "skills").iterdir() if p.is_dir() and (p / "SKILL.md").is_file()}
check = grok_discovery_check(project, expected)
if check.outcome != "pass":
    print(f"FAIL grok_discovery_check: {check.outcome} {check.detail}", file=sys.stderr)
    raise SystemExit(3 if check.outcome in {"blocked", "not_run"} else 1)
print(check.detail)
PY

echo "test_grok_native: PASS"
