#!/usr/bin/env bash
# Native Cursor discovery B and policy C through `mr doctor --native` on a
# disposable project. Level A is the static `.cursor` layout; B requires a real
# Cursor `sessionStart`; C requires `beforeShellExecution` allow/deny/ask
# observed via Cursor without --force/--yolo.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)

# Resolve the real binary first: a stale `agent` symlink must not shadow it on PATH.
AGENT=$(command -v agent || command -v cursor-agent || true)
if [ -z "$AGENT" ] && [ -x "${HOME}/.local/bin/agent" ]; then
  AGENT="${HOME}/.local/bin/agent"
fi
if [ -z "$AGENT" ]; then
  echo "blocked: agent binary not on PATH" >&2
  exit 3
fi
AGENT_DIR=$(dirname "$AGENT")
export PATH="$AGENT_DIR:$PATH"
if ! command -v cargo >/dev/null 2>&1; then
  echo "blocked: cargo not on PATH for the native installer" >&2
  exit 3
fi

VERSION=$("$AGENT" --version)
echo "agent --version → ${VERSION}"
if ! "$AGENT" --list-models >/dev/null 2>&1; then
  echo "not_run: agent authentication required for headless discovery/policy" >&2
  exit 3
fi

TMP=$(mktemp -d /tmp/machineroom-cursor-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
PROJECT="$TMP/project"
mkdir -p "$PROJECT" "$TMP/home"
MR_BIN="$ROOT/runtime/target/debug/mr"
if [ ! -x "$MR_BIN" ]; then
  cargo build --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null
fi

install_full() {
  HOME="$TMP/home" XDG_CONFIG_HOME="$TMP/home/.config" \
    "$MR_BIN" install --harness grok-build --components full --repo "$PROJECT" \
    --json >"$TMP/install.json"
}
install_full

# A/B/C use the installed `.cursor` tree; static A is part of the same report.
set +e
HOME="$TMP/home" XDG_CONFIG_HOME="$TMP/home/.config" \
  "$MR_BIN" doctor --harness cursor --target "$PROJECT" --source "$ROOT" --native --json \
  >"$TMP/report.json"
report_rc=$?
set -e
echo "mr doctor --harness cursor --native exit=${report_rc}"

# N17: a remote agent failure (crash, timeout, quota) yields `blocked` for B/C. That is
# an abstention, not a verdict on the installed hooks: report it as exit 3, never PASS.
blocked=$(python3 - "$TMP/report.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
print("; ".join(f"{c['id']}: {c['detail']}" for c in report["checks"]
                if c["id"] in {"cursor-native-discovery", "cursor-native-policy"} and c["outcome"] == "blocked"))
PY
)
if [[ -n "$blocked" ]]; then
  echo "blocked: remote Cursor agent unavailable — $blocked" >&2
  exit 3
fi

python3 - "$TMP/report.json" "$report_rc" "$TMP/project" <<'PY'
import json, sys
from pathlib import Path

report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {c["id"]: c for c in report["checks"]}
caps = report.get("capabilities") or {}
assert by_id["cursor-static-install"]["outcome"] == "pass", by_id
assert by_id["cursor-cli-version"]["outcome"] == "pass", by_id
# B must come from Cursor sessionStart, not filesystem alone.
assert caps.get("B") == "pass", report
assert by_id["cursor-native-discovery"]["outcome"] == "pass", by_id
# C: allow/deny/ask via Cursor-invoked beforeShellExecution, never --force/--yolo.
assert by_id["cursor-native-policy"]["outcome"] == "pass", by_id
assert caps.get("C") == "pass", report
assert report["outcome"] == "pass", report
detail = by_id["cursor-native-policy"]["detail"]
assert "without --force/--yolo" in detail, detail
receipt = Path(sys.argv[3]) / ".machineroom-cursor-policy" / "policy-receipt.json"
assert receipt.is_file(), receipt
data = json.loads(receipt.read_text(encoding="utf-8"))
assert data.get("force_flags") is False, data
assert data.get("decisions") == {"allow": "allow", "deny": "deny", "ask": "ask"}, data
assert int(sys.argv[2]) == 0, sys.argv[2]
print("Cursor native A/B:", by_id["cursor-native-discovery"]["detail"])
print("Cursor native C pass:", detail)
PY

# Negative: corrupt hooks.json — A/B must fail even if skill paths still exist.
rm -f "$PROJECT/.cursor/hooks.json"
set +e
HOME="$TMP/home" XDG_CONFIG_HOME="$TMP/home/.config" \
  "$MR_BIN" doctor --harness cursor --target "$PROJECT" --source "$ROOT" --native --json \
  >"$TMP/report-corrupt.json"
corrupt_rc=$?
set -e
python3 - "$TMP/report-corrupt.json" "$corrupt_rc" <<'PY'
import json, sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
by_id = {c["id"]: c for c in report["checks"]}
# Static A or native B must fail when hooks.json is gone.
assert by_id["cursor-static-install"]["outcome"] == "fail" or by_id["cursor-native-discovery"]["outcome"] == "fail", by_id
assert int(sys.argv[2]) == 1, sys.argv[2]
print("seeded hooks.json absence breaks discovery as required")
PY

# Explicit planner/worker/verifier presence after a clean reinstall.
install_full
python3 - "$PROJECT" <<'PY'
import sys
from pathlib import Path
agents = {p.name for p in (Path(sys.argv[1]) / ".cursor" / "agents").glob("*.md")}
for name in ("mr-planner.md", "mr-worker.md", "mr-verifier.md"):
    assert name in agents, agents
print("Cursor agents delegated:", sorted(agents))
PY

echo "Cursor native lifecycle OK (A/B/C pass without --force/--yolo)"
exit 0
