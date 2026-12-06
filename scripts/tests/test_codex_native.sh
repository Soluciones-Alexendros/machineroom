#!/usr/bin/env bash
# Codex App Server discovery from a release-shaped fixture outside the checkout.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if ! command -v codex >/dev/null 2>&1; then
  echo "not_run: codex binary not on PATH" >&2
  exit 3
fi

TMP=$(mktemp -d /tmp/machineroom-codex-native-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/project" "$TMP/home/.codex" "$TMP/release"
git -C "$ROOT" archive HEAD | tar -xf - -C "$TMP/release"
export HOME="$TMP/home" CODEX_HOME="$TMP/home/.codex"
export XDG_DATA_HOME="$TMP/data" XDG_CONFIG_HOME="$TMP/config"
export PYTHONPATH="$ROOT/tools"

python3 - "$TMP/release" "$TMP/project" <<'PY'
import json
import sys
from pathlib import Path

from harness.codex import codex_discovery_check
from harness.installer import Harness, HarnessInstaller, RuntimeManager, catalog_skills, sync_runtime

source, project = map(Path, sys.argv[1:])
runtime = Path.home() / ".machineroom"
version = json.loads((source / "package.json").read_text())["version"]
sync_runtime(source, runtime, origin=f"release:{version}")
HarnessInstaller(RuntimeManager(override=runtime), Harness.CODEX, repo=project).install()
result = codex_discovery_check(project, set(catalog_skills(runtime)))
print(f"Codex discovery: {result.outcome} · {result.detail}")
raise SystemExit({"pass": 0, "not_run": 3, "blocked": 3}.get(result.outcome, 1))
PY
