#!/usr/bin/env bash
# Claude Code install gate: native packages, doctor A/C, digest and settings drift,
# and the same blocked `mr run` / `mr-mcp` contract as the other harnesses.
#
# Usage: test_claude_install.sh --binaries DIR --payload DIR [--work DIR]
# Exit: 0 pass · 1 failure · 3 not_run (a real dependency is missing).
set -euo pipefail

BINARIES=""
PAYLOAD=""
WORK=""

usage() {
  sed -n '2,7p' "$0"
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --binaries) BINARIES="${2:-}"; shift 2 ;;
    --payload) PAYLOAD="${2:-}"; shift 2 ;;
    --work) WORK="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done

if [ -z "$BINARIES" ] || [ -z "$PAYLOAD" ]; then
  usage >&2
  exit 2
fi
if [ ! -x "$BINARIES/mr" ] || [ ! -x "$BINARIES/mr-mcp" ]; then
  echo "not_run: mr or mr-mcp missing under $BINARIES" >&2
  exit 3
fi

WORK="${WORK:-$(mktemp -d)}"
mkdir -p "$WORK/home" "$WORK/repo"
export HOME="$WORK/home"
export XDG_DATA_HOME="$HOME/.local/share"
MR="$BINARIES/mr"
MCP="$BINARIES/mr-mcp"

"$MR" install --source "$PAYLOAD" --allow-unauthenticated --json >"$WORK/runtime.json"
"$MR" install --harness claude-code --repo "$WORK/repo" --json >"$WORK/install.json"
python3 - "$WORK/install.json" "$WORK/repo" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
repo = sys.argv[2]
assert report["status"] == "ok", report
assert ( __import__("pathlib").Path(repo) / ".claude/.machineroom-install.json").is_file()
PY

runtime="$XDG_DATA_HOME/machineroom/current"
"$MR" doctor --harness claude-code --target "$WORK/repo" --source "$runtime" --json \
  >"$WORK/doctor.json"
python3 - "$WORK/doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
wanted = {
    "claude-code-skill-links": "pass",
    "claude-code-settings": "pass",
    "claude-code-shell-gate": "pass",
}
found = {item["id"]: item["outcome"] for item in report["checks"] if item["id"] in wanted}
assert found == wanted, found
assert report["outcome"] == "pass", report
PY

skill="$WORK/repo/.claude/skills/role-linux/SKILL.md"
cp "$skill" "$WORK/skill.bak"
printf 'tampered\n' >"$skill"
set +e
"$MR" doctor --harness claude-code --target "$WORK/repo" --source "$runtime" --json \
  >"$WORK/digest.json"
digest_rc=$?
set -e
test "$digest_rc" -eq 1
python3 - "$WORK/digest.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
item = next(check for check in report["checks"] if check["id"] == "claude-code-skill-links")
assert item["outcome"] == "fail", item
PY
"$MR" repair --harness claude-code --repo "$WORK/repo" --source "$runtime" --json >/dev/null

cp "$WORK/repo/.claude/settings.json" "$WORK/settings.bak"
python3 - "$WORK/repo/.claude/settings.json" <<'PY'
import json, sys
from pathlib import Path
path = Path(sys.argv[1])
document = json.loads(path.read_text())
document["permissions"] = {"allow": ["Bash"]}
path.write_text(json.dumps(document, indent=2) + "\n")
PY
set +e
"$MR" doctor --harness claude-code --target "$WORK/repo" --source "$runtime" --json \
  >"$WORK/settings.json"
settings_rc=$?
set -e
test "$settings_rc" -eq 1
python3 - "$WORK/settings.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
item = next(check for check in report["checks"] if check["id"] == "claude-code-settings")
assert item["outcome"] == "fail", item
assert "foreign settings" in item["detail"], item
PY
cp "$WORK/settings.bak" "$WORK/repo/.claude/settings.json"

set +e
"$MR" run not-a-registered-operation --repo "$WORK/repo" >"$WORK/run.json"
run_rc=$?
set -e
test "$run_rc" -eq 3
python3 - "$WORK/run.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
assert report["outcome"] == "blocked", report
PY

python3 - "$MCP" "$WORK/repo" <<'PY'
import json, subprocess, sys
mcp, repo = sys.argv[1], sys.argv[2]
proc = subprocess.Popen(
    [mcp, "--repo", repo],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    text=True,
)
assert proc.stdin and proc.stdout
def rpc(message):
    proc.stdin.write(json.dumps(message) + "\n")
    proc.stdin.flush()
    return json.loads(proc.stdout.readline())
rpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})
proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()
reply = rpc({
    "jsonrpc": "2.0",
    "id": 2,
    "method": "tools/call",
    "params": {"name": "status", "arguments": {}},
})
assert "result" in reply, reply
proc.kill()
proc.wait()
PY

set +e
"$MR" doctor --harness claude-code --native --target "$WORK/repo" --source "$runtime" --json \
  >"$WORK/native.json"
native_rc=$?
set -e
python3 - "$WORK/native.json" "$native_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
code = int(sys.argv[2])
item = next(check for check in report["checks"] if check["id"] == "claude-code-native-discovery")
if item["outcome"] == "not_run":
    assert code == 3, (code, item)
    assert "claude binary" in item["detail"], item
elif item["outcome"] == "pass":
    assert code == 0, (code, item)
else:
    raise SystemExit(f"native discovery {item}")
PY

echo "claude-install: pass"
