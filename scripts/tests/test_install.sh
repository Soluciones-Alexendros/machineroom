#!/bin/bash
# Native harness matrix: runtime fixture + grok-build, codex and opencode.
# Pi is deliberately absent: the native adapters must reject it.
set -euo pipefail
echo "HARNESS_MATRIX: grok-build,codex,opencode"

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SKILL_COUNT=$(find "$ROOT/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l | tr -d " ")
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")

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
HOME_DIR="$TMP/home"
RUNTIME="$HOME_DIR/.machineroom"
REPO="$TMP/repo"
mkdir -p "$HOME_DIR" "$REPO"
# Isolate from the operator shell: a leaked XDG_CONFIG_HOME points diagnose
# at the real ~/.config/opencode instead of a disposable HOME.
export HOME="$HOME_DIR"
export XDG_CONFIG_HOME="$HOME_DIR/.config"
mkdir -p "$XDG_CONFIG_HOME"

# Build a runtime fixture (release-shaped tree without .git) and its manifest.
python3 - "$ROOT" "$RUNTIME" "$VERSION" <<'PY'
import hashlib, json, shutil, sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]) / "tools"))
from harness.installer import RUNTIME_PAYLOAD_DIRS, RUNTIME_PAYLOAD_FILES  # noqa: E402

root, runtime, version = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
runtime.mkdir(parents=True, exist_ok=True)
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

cli() { "$MR_BIN" "$@"; }

doctor() {
  cli doctor --harness "$1" --target "$REPO" --source "$ROOT" --home "$HOME_DIR" --full --json
}

# --- codex: project scope, real directories, idempotence ---
cli install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/codex.json"
python3 - "$TMP/codex.json" "$SKILL_COUNT" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["harnesses"]["codex"]["installed"] == int(sys.argv[2]), d
assert d["harnesses"]["codex"]["changed"] == int(sys.argv[2]), d
PY
test "$(find "$REPO/.agents/skills" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')" = "$SKILL_COUNT"
test -f "$REPO/.agents/skills/project-status/.machineroom-skill.json"
test -f "$REPO/.agents/.machineroom-install.json"
if find "$REPO/.agents/skills" -maxdepth 1 -type l | grep -q .; then
  echo "FAIL codex install must not create symlinks"; exit 1
fi
cli install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/codex2.json"
python3 - "$TMP/codex2.json" "$SKILL_COUNT" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["harnesses"]["codex"]["changed"] == 0, d
assert d["harnesses"]["codex"]["skipped"] == int(sys.argv[2]), d
PY

# --- opencode: user scope under XDG ---
XDG="$HOME_DIR/.config"
mkdir -p "$XDG"
export XDG_CONFIG_HOME="$XDG"
cli install --harness opencode --user --runtime "$RUNTIME" --json >"$TMP/opencode.json"
python3 - "$TMP/opencode.json" "$SKILL_COUNT" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["harnesses"]["opencode"]["installed"] == int(sys.argv[2]), d
PY
OC="$XDG/opencode/skills"
test "$(find "$OC" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')" = "$SKILL_COUNT"
test -f "$XDG/opencode/.machineroom-install.json"
if find "$OC" -maxdepth 1 -type l | grep -q .; then
  echo "FAIL opencode user install must not create symlinks"; exit 1
fi
OC_REPO="$TMP/opencode-repo"
mkdir -p "$OC_REPO"
cli install --harness opencode --repo "$OC_REPO" --runtime "$RUNTIME" --json >/dev/null
cli doctor --harness opencode --target "$OC_REPO" --source "$ROOT" --home "$HOME_DIR" --json >"$TMP/opencode-doctor.json"
python3 - "$TMP/opencode-doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
assert report["outcome"] == "pass", report
PY

# --- grok-build: project full components + user full components ---
cli install --harness grok-build --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/grok.json"
python3 - "$TMP/grok.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok" and d["harnesses"]["grok-build"]["components"] == "full", d
PY
test -f "$REPO/.cursor/agents/mr-verifier.md"
test -f "$REPO/.cursor/hooks.json"
test -f "$REPO/.cursor/rules/machineroom.mdc"
test -f "$REPO/.cursor/.machineroom-install.json"
test "$(find "$REPO/.cursor/skills" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')" = "$SKILL_COUNT"
if find "$REPO/.cursor" -type l | grep -q .; then
  echo "FAIL grok-build install must not create symlinks"; exit 1
fi

cli install --harness grok-build --user --runtime "$RUNTIME" --json >"$TMP/grok-user.json"
python3 - "$TMP/grok-user.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["harnesses"]["grok-build"]["scope"] == "user", d
assert "rules/machineroom.mdc" in d["harnesses"]["grok-build"]["omitted"], d
PY
test -f "$HOME_DIR/.cursor/hooks.json"
test -d "$HOME_DIR/.cursor/skills/project-status"
test ! -e "$HOME_DIR/.cursor/rules/machineroom.mdc"
python3 - "$HOME_DIR/.cursor/hooks.json" "$RUNTIME" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
cmds = [entry["command"] for entries in data["hooks"].values() for entry in entries]
assert cmds, data
assert all(c.startswith("python3 " + sys.argv[2]) for c in cmds), cmds
PY

# --- doctor: manifest + digests are the level A gate ---
doctor all >"$TMP/doctor.json"
python3 - "$TMP/doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
by_id = {check["id"]: check for check in report["checks"]}
for harness in ("grok-build", "codex"):
    assert by_id[f"{harness}-skill-links"]["outcome"] == "pass", by_id
assert by_id["opencode-skill-links"]["outcome"] in {"pass", "not_applicable"}, by_id
assert by_id["cursor-full-components"]["outcome"] == "pass", by_id
assert report["outcome"] == "pass", report
PY

# --- tampered package fails doctor and mr repair restores it ---
rm -f "$REPO/.agents/skills/project-status/SKILL.md"
set +e
doctor codex >"$TMP/doctor-broken.json"
broken_rc=$?
set -e
python3 - "$TMP/doctor-broken.json" "$broken_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["codex-skill-links"]["outcome"] == "fail", by_id
assert int(sys.argv[2]) == 1, sys.argv[2]
PY
cli repair --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/repair.json"
test -f "$REPO/.agents/skills/project-status/SKILL.md"
doctor codex >"$TMP/doctor-fixed.json"
python3 - "$TMP/doctor-fixed.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
assert report["outcome"] == "pass", report
PY

# --- uninstall removes only owned resources ---
cli uninstall --harness codex --repo "$REPO" --json >"$TMP/un-codex.json"
python3 - "$TMP/un-codex.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "ok", d
assert "project-status" in d["harnesses"]["codex"]["removed"], d
PY
test ! -e "$REPO/.agents/skills/project-status"
test ! -e "$REPO/.agents/.machineroom-install.json"

# foreign skill is retained by codex uninstall
mkdir -p "$REPO/.agents/skills/foreign"
echo keep >"$REPO/.agents/skills/foreign/x"
cli install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >/dev/null
cli uninstall --harness codex --repo "$REPO" --json >"$TMP/un-codex2.json"
test "$(cat "$REPO/.agents/skills/foreign/x")" = "keep"
rm -rf "$REPO/.agents/skills/foreign"

# --- legacy symlink installs still diagnose and uninstall ---
LEGACY="$TMP/legacy"
mkdir -p "$LEGACY/.agents/skills"
for skill in "$RUNTIME"/skills/*; do
  [ -d "$skill" ] || continue
  ln -s "$skill" "$LEGACY/.agents/skills/$(basename "$skill")"
done
python3 - "$LEGACY/.agents/.machineroom-install-manifest.json" "$RUNTIME" <<'PY'
import json, sys
from pathlib import Path
names = sorted(path.name for path in (Path(sys.argv[2]) / "skills").iterdir() if (path / "SKILL.md").is_file())
json.dump({"schema_version": 2, "source_root": sys.argv[2], "resources": names}, open(sys.argv[1], "w"))
PY
cli doctor --harness codex --target "$LEGACY" --source "$ROOT" --home "$HOME_DIR" --json >"$TMP/legacy-doctor.json"
python3 - "$TMP/legacy-doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
by_id = {check["id"]: check for check in report["checks"]}
assert by_id["codex-skill-links"]["outcome"] == "pass", by_id
PY
cli uninstall --harness codex --repo "$LEGACY" --json >/dev/null
test ! -e "$LEGACY/.agents/skills/project-status"

# --- flat legacy shims map to the harness project root ---
FLAT="$TMP/flat-cursor"
MR_BIN="$MR_BIN" bash "$ROOT/scripts/install-cursor.sh" --target "$FLAT" --yes --json >"$TMP/flat-cursor.json"
test -d "$FLAT/.cursor/skills/project-status"
test -f "$FLAT/.cursor/.machineroom-install.json"

FLAT_O="$TMP/flat-opencode"
MR_BIN="$MR_BIN" bash "$ROOT/scripts/install-opencode.sh" --target "$FLAT_O" --yes --json >"$TMP/flat-opencode.json"
test -d "$FLAT_O/.opencode/skills/project-status"

WRAP_DRY=$(HOME="$HOME_DIR" MR_BIN="$MR_BIN" bash "$ROOT/scripts/install.sh" --harness codex --target "$REPO/.codex/skills" --dry-run --json)
printf '%s' "$WRAP_DRY" >"$TMP/wrap-dry.json"
python3 - "$TMP/wrap-dry.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["status"] == "simulated" and d["runtime"]["reused"] is True, d
PY

# --- Pi is rejected by the unified installer ---
if bash "$ROOT/scripts/install.sh" --harness pi --target "$TMP/pi" --yes --json >/dev/null 2>&1; then
  echo "FAIL: Pi should be rejected"; exit 1
fi

echo "install tests OK"
