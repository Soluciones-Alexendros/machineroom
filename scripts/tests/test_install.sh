#!/bin/bash
# Unified installer matrix: runtime + grok-build, codex and opencode.
# Pi is deliberately absent: the installer must reject it.
set -euo pipefail
echo "HARNESS_MATRIX: grok-build,codex,opencode"

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SKILL_COUNT=$(find "$ROOT/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l | tr -d " ")
VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/package.json")
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
HOME_DIR="$TMP/home"
RUNTIME="$HOME_DIR/.machineroom"
REPO="$TMP/repo"
mkdir -p "$HOME_DIR" "$REPO"
# Isolate from the operator shell: a leaked XDG_CONFIG_HOME points diagnose
# at the real ~/.config/opencode instead of the disposable HOME.
export HOME="$HOME_DIR"
export XDG_CONFIG_HOME="$HOME_DIR/.config"
mkdir -p "$XDG_CONFIG_HOME"

# Home runtime accepts only a release-shaped tree (no .git), so stage the payload.
RELEASE="$TMP/release"
PYTHONPATH="$ROOT/tools" python3 - "$ROOT" "$RELEASE" <<'PY'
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

cli() {
  PYTHONPATH="$ROOT/tools" HOME="$HOME_DIR" XDG_CONFIG_HOME="$XDG_CONFIG_HOME" \
    python3 "$ROOT/tools/harness/installer_cli.py" "$@"
}

json_assert() {
  python3 - "$1" "$2" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert eval(sys.argv[2]), d
PY
}

# --- runtime: verified payload from a release-shaped tree ---
cli runtime-install --version "$VERSION" --source "$RELEASE" --runtime "$RUNTIME" --json >"$TMP/runtime.json"
json_assert "$TMP/runtime.json" "d['status']=='ok' and d['version']=='$VERSION'"
test -d "$RUNTIME/skills"
test -f "$RUNTIME/.runtime-manifest.json"
test -f "$RUNTIME/extensions/machineroom/deny-list.json"
test ! -e "$RUNTIME/extensions/machineroom/index.ts"

# runtime dry-run writes nothing
DRY_RUNTIME="$TMP/dry-runtime"
cli runtime-install --version "$VERSION" --source "$RELEASE" --runtime "$DRY_RUNTIME" --dry-run --json >"$TMP/runtime-dry.json"
json_assert "$TMP/runtime-dry.json" "d['status']=='simulated'"
test ! -e "$DRY_RUNTIME"

# --- codex: project scope, absolute links, idempotence ---
cli harness-install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/codex.json"
json_assert "$TMP/codex.json" "d['status']=='ok' and d['installed']==$SKILL_COUNT"
test "$(find "$REPO/.agents/skills" -maxdepth 1 -type l | wc -l | tr -d ' ')" = "$SKILL_COUNT"
for link in "$REPO/.agents/skills"/*; do
  case "$(readlink -- "$link")" in /*) ;; *) echo "FAIL codex link not absolute: $link"; exit 1 ;; esac
done
cli harness-install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/codex2.json"
json_assert "$TMP/codex2.json" "d['changed']==0 and d['skipped']==$SKILL_COUNT"

# --- opencode: user scope relative links under XDG ---
# Pin XDG for the rest of the script so diagnose/verify match the install path
# even when the parent shell already exports XDG_CONFIG_HOME (Omarchy/desktop).
XDG="$HOME_DIR/.config"
mkdir -p "$XDG"
export XDG_CONFIG_HOME="$XDG"
cli harness-install --harness opencode --user --runtime "$RUNTIME" --json >"$TMP/opencode.json"
json_assert "$TMP/opencode.json" "d['status']=='ok' and d['installed']==$SKILL_COUNT"
OC="$XDG/opencode/skills"
test "$(find "$OC" -maxdepth 1 -type l | wc -l | tr -d ' ')" = "$SKILL_COUNT"
for link in "$OC"/*; do
  case "$(readlink -- "$link")" in /*) echo "FAIL opencode user link absolute: $link"; exit 1 ;; esac
done

# --- grok-build: project full components + user full components ---
cli harness-install --harness grok-build --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/grok.json"
json_assert "$TMP/grok.json" "d['status']=='ok' and d['components']=='full' and d['scope']=='project'"
test -L "$REPO/.cursor/agents/mr-verifier.md"
test -L "$REPO/.cursor/hooks.json"
test -L "$REPO/.cursor/rules/machineroom.mdc"
test "$(find "$REPO/.cursor/skills" -maxdepth 1 -type l | wc -l | tr -d ' ')" = "$SKILL_COUNT"

cli harness-install --harness grok-build --user --runtime "$RUNTIME" --json >"$TMP/grok-user.json"
json_assert "$TMP/grok-user.json" "d['status']=='ok' and d['scope']=='user'"
test -L "$HOME_DIR/.cursor/hooks.json"
test -L "$HOME_DIR/.cursor/skills/project-status"
python3 - "$HOME_DIR/.cursor/hooks.json" "$RUNTIME" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
cmds = [entry["command"] for entries in data["hooks"].values() for entry in entries]
assert cmds, data
assert all(c.startswith("python3 " + sys.argv[2]) for c in cmds), cmds
PY

# --- diagnose / verify / repair ---
cli diagnose --repo "$REPO" --runtime "$RUNTIME" --offline --json >"$TMP/diag.json"
json_assert "$TMP/diag.json" "d['status']=='ok'"
cli verify --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/verify.json"
json_assert "$TMP/verify.json" "d['outcome']=='pass'"

rm -f "$REPO/.agents/skills/project-status"
cli diagnose --repo "$REPO" --runtime "$RUNTIME" --offline --json >"$TMP/diag-broken.json" || true
json_assert "$TMP/diag-broken.json" "'codex:project' in d['deviations']"
cli repair --harness codex --repo "$REPO" --runtime "$RUNTIME" --source "$RELEASE" --json >"$TMP/repair.json"
test -L "$REPO/.agents/skills/project-status"
cli verify --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/verify2.json"
json_assert "$TMP/verify2.json" "d['outcome']=='pass'"

# --- uninstalls remove only owned resources ---
cli harness-uninstall --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/un-codex.json"
json_assert "$TMP/un-codex.json" "d['status']=='ok' and 'project-status' in d['removed']"
test ! -e "$REPO/.agents/skills/project-status"

# foreign skill is retained by codex uninstall
mkdir -p "$REPO/.agents/skills/foreign"
echo keep >"$REPO/.agents/skills/foreign/x"
cli harness-install --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >/dev/null
cli harness-uninstall --harness codex --repo "$REPO" --runtime "$RUNTIME" --json >"$TMP/un-codex2.json"
test "$(cat "$REPO/.agents/skills/foreign/x")" = "keep"
rm -rf "$REPO/.agents/skills/foreign"

# --- legacy flat installers still work for their harnesses ---
FLAT="$TMP/flat-cursor"
bash "$ROOT/scripts/install-cursor.sh" --target "$FLAT" --yes --json >"$TMP/flat-cursor.json"
json_assert "$TMP/flat-cursor.json" "d['installed']==$SKILL_COUNT"
test "$(find "$FLAT" -maxdepth 1 -type l | wc -l | tr -d ' ')" = "$SKILL_COUNT"

FLAT_O="$TMP/flat-opencode"
bash "$ROOT/scripts/install-opencode.sh" --target "$FLAT_O" --yes --json >"$TMP/flat-opencode.json"
json_assert "$TMP/flat-opencode.json" "d['installed']==$SKILL_COUNT"

# --- wrapper maps flat skills targets to the harness project root ---
WRAP_DRY=$(HOME="$HOME_DIR" bash "$ROOT/scripts/install.sh" --harness codex --target "$REPO/.codex/skills" --dry-run --json)
printf '%s' "$WRAP_DRY" >"$TMP/wrap-dry.json"
json_assert "$TMP/wrap-dry.json" "d['dry_run'] is True and d['target']=='$REPO/.agents'"

# --- Pi is rejected by the unified installer ---
if bash "$ROOT/scripts/install.sh" --harness pi --target "$TMP/pi" --yes --json >/dev/null 2>&1; then
  echo "FAIL: Pi should be rejected"; exit 1
fi

# --- host runtime is release-only: sync origin is refused ---
if HOME="$HOME_DIR" PYTHONPATH="$ROOT/tools" python3 - "$ROOT" "$RUNTIME" <<'PY'
import sys
from pathlib import Path
from harness.installer import sync_runtime
try:
    sync_runtime(Path(sys.argv[1]), Path(sys.argv[2]), origin="sync")
except ValueError:
    raise SystemExit(1)
PY
then
  echo "FAIL: sync origin should be refused for the home runtime"; exit 1
fi

echo "install tests OK"
