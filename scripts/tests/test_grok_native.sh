#!/bin/bash
# Grok Build native discovery (level B): grok inspect must list the catalog.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if ! command -v grok >/dev/null 2>&1; then
  echo "blocked: grok binary not on PATH" >&2
  exit 3
fi
TMP=$(mktemp -d /tmp/machineroom-grok-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
HOME_DIR="$TMP/home"
PROJECT="$TMP/project"
RUNTIME="$HOME_DIR/.machineroom"
RELEASE="$TMP/release"
mkdir -p "$HOME_DIR" "$PROJECT"
VERSION=$(python3 -c 'import json; print(json.load(open("package.json"))["version"])' "$ROOT")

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

HOME="$HOME_DIR" PYTHONPATH="$ROOT/tools" python3 "$ROOT/tools/harness/installer_cli.py" \
  runtime-install --version "$VERSION" --source "$RELEASE" --runtime "$RUNTIME" --json >"$TMP/runtime.json"
HOME="$HOME_DIR" PYTHONPATH="$ROOT/tools" python3 "$ROOT/tools/harness/installer_cli.py" \
  harness-install --harness grok-build --repo "$PROJECT" --runtime "$RUNTIME" --json >"$TMP/install.json"

# Use the real HOME for the client: a temp HOME has no Grok auth and the
# wrapper can block waiting for an account. Discovery still reads the
# project-scoped .cursor/skills links created above.
grok inspect --json >"$TMP/inspect.json" 2>"$TMP/inspect.err" || {
  echo "blocked: grok inspect failed" >&2
  cat "$TMP/inspect.err" >&2
  exit 3
}

python3 - "$TMP/inspect.json" "$ROOT/skills" <<'PY'
import json, sys
from pathlib import Path
report = json.load(open(sys.argv[1]))
expected = {p.name for p in Path(sys.argv[2]).iterdir() if p.is_dir() and (p / "SKILL.md").is_file()}
found = {str(item.get("name")) for item in report.get("skills", []) if isinstance(item, dict)}
missing = sorted(expected - found)
if missing:
    print(f"FAIL grok-build native discovery missing: {missing}", file=sys.stderr)
    raise SystemExit(1)
print(f"grok-build native discovery OK: {len(expected)} skills")
PY

# Exercise the product check too (read-only, same binary).
uv run --project "$ROOT/tools" --frozen python - "$PROJECT" "$ROOT" <<'PY'
import sys
from pathlib import Path

catalog = Path(sys.argv[2])
sys.path.insert(0, str(catalog / "tools"))
from harness.grok import grok_discovery_check

project = Path(sys.argv[1])
expected = {p.name for p in (catalog / "skills").iterdir() if p.is_dir() and (p / "SKILL.md").is_file()}
check = grok_discovery_check(project, expected)
if check.outcome != "pass":
    print(f"FAIL grok_discovery_check: {check.outcome} {check.detail}", file=sys.stderr)
    raise SystemExit(1)
print(check.detail)
PY

echo "test_grok_native: PASS"
