#!/usr/bin/env bash
# Runs inside the disposable Arch container with a read-only checkout.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MODE=${1:?expected pinned or latest}
IMAGE=${2:?expected image digest}
EVIDENCE=${3:?expected evidence directory}
MCP_CLIENTS=${4:-}
PINS="$ROOT/scripts/tests/fixtures/arch-canary-versions.json"
GROK_FEED=https://x.ai/cli/unified

case "$MODE" in
  pinned|latest) ;;
  *) echo "Invalid canary mode: $MODE" >&2; exit 2 ;;
esac

mkdir -p "$EVIDENCE"
printf '%s\n' "$IMAGE" >"$EVIDENCE/image.txt"
pacman -Syu --noconfirm --needed curl git nodejs npm python python-jsonschema python-yaml
pacman -Q >"$EVIDENCE/packages.txt"

WORK=$(mktemp -d)
trap 'rm -rf -- "$WORK"' EXIT
export HOME="$WORK/home"
export XDG_CONFIG_HOME="$WORK/config"
export XDG_DATA_HOME="$WORK/data"
export XDG_CACHE_HOME="$WORK/cache"
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$HOME" "$WORK/bin" "$WORK/source"

pin() {
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$PINS" "$1"
}

ARGS=()
if [[ "$MODE" == pinned ]]; then
  CODEX_VERSION=$(pin codex)
  OPENCODE_VERSION=$(pin opencode)
  GROK_VERSION=$(pin grok-build)
  GROK_CHECKSUM=4a7e09e96ebdd84cb9ed132594a3f2221a3ab6c3408a9df75563cb1de1bfa993
  OPENCODE_CHECKSUM=c70a43cb2fbbf9724aaba2c7fa47124f5af434f382083fab01508e08ed51c93c
  ARGS=(--pins "$PINS" --benchmark-hooks)
else
  CODEX_VERSION=latest
  OPENCODE_VERSION=$(npm view @opencode/cli version)
  GROK_VERSION=$(curl -fsSL --retry 2 --max-time 30 "$GROK_FEED/latest")
  [[ "$GROK_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
  GROK_CHECKSUM=$(curl -fsSL --retry 2 --max-time 30 "$GROK_FEED/agent-host-$GROK_VERSION-linux-x86_64.sha256" | cut -d ' ' -f1)
  [[ "$GROK_CHECKSUM" =~ ^[[:xdigit:]]{64}$ ]]
fi

npm install --no-audit --no-fund --prefix "$WORK/npm" "@openai/codex@$CODEX_VERSION"
[[ "$OPENCODE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
opencode_asset=opencode-linux-x64-baseline.tar.gz
opencode_release="https://github.com/anomalyco/opencode/releases/download/v$OPENCODE_VERSION"
if [[ "$MODE" == latest ]]; then
  OPENCODE_CHECKSUM=$(curl -fsSL --retry 2 --max-time 30 "$opencode_release/SHA256SUMS" \
    | awk -v asset="$opencode_asset" '$2 == asset || $2 == "*" asset {print $1}')
fi
[[ "$OPENCODE_CHECKSUM" =~ ^[[:xdigit:]]{64}$ ]]
curl -fsSL --retry 2 --max-time 300 -o "$WORK/$opencode_asset" "$opencode_release/$opencode_asset"
printf '%s  %s\n' "$OPENCODE_CHECKSUM" "$WORK/$opencode_asset" | sha256sum --check
opencode_entry=$(tar -tzf "$WORK/$opencode_asset" | awk '$0=="opencode" || $0=="./opencode"')
tar -xOzf "$WORK/$opencode_asset" -- "$opencode_entry" >"$WORK/bin/opencode"
chmod 0755 "$WORK/bin/opencode"
curl -fsSL --retry 2 --max-time 300 -o "$WORK/bin/grok" "$GROK_FEED/agent-host-$GROK_VERSION-linux-x86_64"
printf '%s  %s\n' "$GROK_CHECKSUM" "$WORK/bin/grok" | sha256sum --check
chmod 0755 "$WORK/bin/grok"
export PATH="$WORK/bin:$WORK/npm/node_modules/.bin:$PATH"
if [[ -n "$MCP_CLIENTS" ]]; then
  install -m 0755 "$WORK/bin/opencode" "$WORK/bin/grok" "$MCP_CLIENTS/"
fi

git -C "$ROOT" -c safe.directory="$ROOT" archive HEAD | tar -xf - -C "$WORK/source"
# The native installer verifies a release-shaped payload: provide the static
# binary and the deterministic inventory the release pipeline would ship.
if [[ -n "${MR_CANARY_BIN_DIR:-}" ]]; then
  install -D -m 0755 -- "$MR_CANARY_BIN_DIR/mr" "$WORK/source/bin/mr"
  install -D -m 0755 -- "$MR_CANARY_BIN_DIR/mr-mcp" "$WORK/source/bin/mr-mcp"
fi
if [[ -x "$WORK/source/bin/mr" ]]; then
  "$WORK/source/bin/mr" release lock --root "$WORK/source"
elif [[ -n "${MR_BIN:-}" ]]; then
  "$MR_BIN" release lock --root "$WORK/source"
else
  echo "ERROR: mr binary required to write machineroom.lock" >&2
  exit 1
fi
PYTHONPATH="$ROOT/tools" python3 -m harness.arch_canary --source "$WORK/source" --image "$IMAGE" "${ARGS[@]}" \
  | tee "$EVIDENCE/report.json"
