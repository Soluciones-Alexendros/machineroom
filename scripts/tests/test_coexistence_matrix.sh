#!/usr/bin/env bash
# Coexistence matrix: .claude + .grok + .cursor together, duplicate/settings
# failures, and surgical uninstall of one surface.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MR_BIN="${MR_BIN:-$ROOT/runtime/target/debug/mr}"
if [[ ! -x "$MR_BIN" ]]; then
  echo "not_run: mr binary missing at $MR_BIN" >&2
  exit 3
fi
WORKDIR=$(mktemp -d)
trap 'rm -rf "$WORKDIR"' EXIT
export HOME="$WORKDIR/home"
mkdir -p "$HOME"
REPO="$WORKDIR/repo"
mkdir -p "$REPO"
printf '%s\n' '{"mcpServers":{"other":{"command":"keep"}}}' >"$REPO/.mcp.json"

for surface in claude-code grok-tui cursor; do
  "$MR_BIN" surface install --surface "$surface" --repo "$REPO" --source "$ROOT"
done

"$MR_BIN" doctor --harness all --target "$REPO" --source "$ROOT" --json >"$WORKDIR/healthy.json" || true
python3 - "$WORKDIR/healthy.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
wanted = {"surface-digest", "surface-settings", "surface-duplicates"}
found = {item["id"]: item["outcome"] for item in report["checks"] if item["id"] in wanted}
assert found == {name: "pass" for name in wanted}, found
PY

mkdir -p "$REPO/.claude/skills/role-linux-alias"
cp "$REPO/.claude/skills/role-linux/SKILL.md" "$REPO/.claude/skills/role-linux-alias/SKILL.md"
"$MR_BIN" doctor --harness all --target "$REPO" --source "$ROOT" --json >"$WORKDIR/dup.json" || true
python3 - "$WORKDIR/dup.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
item = next(check for check in report["checks"] if check["id"] == "surface-duplicates")
assert item["outcome"] == "fail", item
PY
rm -rf "$REPO/.claude/skills/role-linux-alias"

python3 - "$REPO/.mcp.json" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
path.write_text(text.replace('"mcpServers"', '"theme": "dark",\n  "mcpServers"', 1))
PY
"$MR_BIN" doctor --harness all --target "$REPO" --source "$ROOT" --json >"$WORKDIR/settings.json" || true
python3 - "$WORKDIR/settings.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
item = next(check for check in report["checks"] if check["id"] == "surface-settings")
assert item["outcome"] == "fail", item
PY

# Restore the foreign key drift by reinstalling claude-code after rewriting mcp.
printf '%s\n' '{"mcpServers":{"other":{"command":"keep"}}}' >"$REPO/.mcp.json"
"$MR_BIN" surface uninstall --surface claude-code --repo "$REPO"
"$MR_BIN" surface install --surface claude-code --repo "$REPO" --source "$ROOT"

"$MR_BIN" surface uninstall --surface grok-tui --repo "$REPO"
test -f "$REPO/.claude/skills/role-linux/SKILL.md"
test -f "$REPO/.cursor/skills/role-linux/SKILL.md"
test ! -e "$REPO/.grok/skills/role-linux/SKILL.md"
grep -q '"other"' "$REPO/.mcp.json"
echo "coexistence matrix OK"
