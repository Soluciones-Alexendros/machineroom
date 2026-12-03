#!/bin/bash
# Unified runtime install/update against a local release fixture (no network).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(python3 -c 'import json; print(json.load(open("package.json"))["version"])')
TMP=$(mktemp -d /tmp/machineroom-runtime-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
export XDG_DATA_HOME="$TMP/data"
RELEASE="$TMP/release"
STAGE="$TMP/stage/machineroom-${VERSION}"
mkdir -p "$RELEASE" "$STAGE" "$TMP/bin"

# Build a release-shaped tree from the current payload contract.
PYTHONPATH="$ROOT/tools" python3 - "$ROOT" "$STAGE" <<'PY'
import shutil, sys
from pathlib import Path
from harness.installer import RUNTIME_PAYLOAD_DIRS, RUNTIME_PAYLOAD_FILES
root, stage = Path(sys.argv[1]), Path(sys.argv[2])
for relative in RUNTIME_PAYLOAD_DIRS:
    shutil.copytree(root / relative, stage / relative, symlinks=False)
for relative in RUNTIME_PAYLOAD_FILES:
    target = stage / relative
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(root / relative, target)
PY
tar -czf "$RELEASE/machineroom-${VERSION}.tar.gz" -C "$TMP/stage" "machineroom-${VERSION}"
(cd "$RELEASE" && sha256sum "machineroom-${VERSION}.tar.gz" > SHA256SUMS)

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
    raise SystemExit(1 if os.environ.get("MR_FIXTURE_ATTESTATION_FAIL") == "1" else 0)
if args[:2] == ["release", "list"]:
    print(f"v{os.environ['MR_FIXTURE_VERSION']}")
    raise SystemExit(0)
raise SystemExit(2)
PY
chmod +x "$TMP/bin/gh"
export PATH="$TMP/bin:$PATH"
export MR_FIXTURE_RELEASE_DIR="$RELEASE"
export MR_FIXTURE_VERSION="$VERSION"

HOME_DIR="$TMP/home"
mkdir -p "$HOME_DIR"
cli() {
  HOME="$HOME_DIR" PYTHONPATH="$ROOT/tools" python3 "$ROOT/tools/harness/installer_cli.py" "$@"
}

cli runtime-install --version "$VERSION" --runtime "$HOME_DIR/dry" --dry-run --json >"$TMP/dry.json"
python3 - "$TMP/dry.json" "$VERSION" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "simulated" and d["version"] == sys.argv[2], d
PY
test ! -e "$HOME_DIR/dry"
test ! -e "$HOME_DIR/.activation-dry"

cli runtime-install --version "$VERSION" --runtime "$HOME_DIR/.machineroom" --json >"$TMP/install.json"
python3 - "$TMP/install.json" "$VERSION" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["version"] == sys.argv[2], d
print("runtime install OK:", d["version"], d["digest"][:12])
PY
test -f "$HOME_DIR/.machineroom/skills/project-status/SKILL.md"
test -f "$HOME_DIR/.machineroom/tools/execution/deny_list.py"
RUNTIME_ID=$(stat -c '%d:%i' "$HOME_DIR/.machineroom")
cp "$HOME_DIR/.machineroom/.runtime-manifest.json" "$TMP/expected-manifest.json"

cli runtime-update --latest --runtime "$HOME_DIR/.machineroom" --json >"$TMP/update.json"
python3 - "$TMP/update.json" "$VERSION" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["version"] == sys.argv[2], d
print("runtime update --latest OK:", d["version"])
PY

# Idempotent update.
cli runtime-update --latest --runtime "$HOME_DIR/.machineroom" --json >"$TMP/update2.json"
python3 - "$TMP/update2.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok", d
print("runtime update idempotent OK")
PY
test "$(stat -c '%d:%i' "$HOME_DIR/.machineroom")" = "$RUNTIME_ID"
cmp "$HOME_DIR/.machineroom/.runtime-manifest.json" "$TMP/expected-manifest.json"

# Bad checksum must fail before touching the runtime.
BAD="$TMP/bad"
cp -a "$RELEASE" "$BAD"
printf 'tampered' >>"$BAD/machineroom-${VERSION}.tar.gz"
rc=0
MR_FIXTURE_RELEASE_DIR="$BAD" cli runtime-install --version "$VERSION" --runtime "$HOME_DIR/.machineroom" --json >"$TMP/bad.json" 2>"$TMP/bad.log" || rc=$?
test "$rc" = 1

# Attestation denial must fail before touching the runtime.
rc=0
MR_FIXTURE_ATTESTATION_FAIL=1 cli runtime-install --version "$VERSION" --runtime "$HOME_DIR/.machineroom" --json >"$TMP/denied.json" 2>"$TMP/denied.log" || rc=$?
test "$rc" = 1
python3 - "$TMP/bad.json" "$TMP/denied.json" <<'PY'
import json, sys
for path, reason in zip(sys.argv[1:], ("checksum mismatch", "gh attestation verify exited 1"), strict=True):
    report = json.load(open(path))
    assert report["status"] == "failed" and reason in report["detail"], report
PY
test "$(stat -c '%d:%i' "$HOME_DIR/.machineroom")" = "$RUNTIME_ID"
cmp "$HOME_DIR/.machineroom/.runtime-manifest.json" "$TMP/expected-manifest.json"

# Legacy entrypoint delegates to the same Python lifecycle.
HOME="$TMP/home-rs" bash "$ROOT/scripts/runtime-sync.sh" install --version "$VERSION" --json >"$TMP/rs-install.json"
python3 - "$TMP/rs-install.json" "$VERSION" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["version"] == sys.argv[2], d
print("runtime-sync install delegation OK")
PY
HOME="$TMP/home-rs" bash "$ROOT/scripts/runtime-sync.sh" update --latest --json >"$TMP/rs-update.json"
python3 - "$TMP/rs-update.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok", d
print("runtime-sync update delegation OK")
PY

echo "test_runtime_cross_version: PASS"
