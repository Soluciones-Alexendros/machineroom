#!/usr/bin/env bash
# Runs inside the disposable Arch container with a read-only checkout.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MODE=${1:?expected pinned or latest}
IMAGE=${2:?expected image digest}
EVIDENCE=${3:?expected evidence directory}
PINS="$ROOT/scripts/tests/fixtures/arch-canary-versions.json"
GROK_FEED=https://x.ai/cli/unified

case "$MODE" in
  pinned|latest) ;;
  *) echo "Invalid canary mode: $MODE" >&2; exit 2 ;;
esac

mkdir -p "$EVIDENCE"
printf '%s\n' "$IMAGE" >"$EVIDENCE/image.txt"
pacman -Syu --noconfirm --needed curl git nodejs npm python python-yaml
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
  ARGS=(--pins "$PINS")
else
  CODEX_VERSION=latest
  OPENCODE_VERSION=latest
  GROK_VERSION=$(curl -fsSL --retry 2 --max-time 30 "$GROK_FEED/latest")
  [[ "$GROK_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
  GROK_CHECKSUM=$(curl -fsSL --retry 2 --max-time 30 "$GROK_FEED/agent-host-$GROK_VERSION-linux-x86_64.sha256" | cut -d ' ' -f1)
  [[ "$GROK_CHECKSUM" =~ ^[[:xdigit:]]{64}$ ]]
fi

npm install --no-audit --no-fund --prefix "$WORK/npm" \
  "@openai/codex@$CODEX_VERSION" "@opencode/cli@$OPENCODE_VERSION"
curl -fsSL --retry 2 --max-time 300 -o "$WORK/bin/grok" "$GROK_FEED/agent-host-$GROK_VERSION-linux-x86_64"
printf '%s  %s\n' "$GROK_CHECKSUM" "$WORK/bin/grok" | sha256sum --check
chmod 0755 "$WORK/bin/grok"
export PATH="$WORK/bin:$WORK/npm/node_modules/.bin:$PATH"

git -C "$ROOT" -c safe.directory="$ROOT" archive HEAD | tar -xf - -C "$WORK/source"
PYTHONPATH="$ROOT/tools" python3 -m harness.arch_canary --source "$WORK/source" --image "$IMAGE" "${ARGS[@]}" \
  | tee "$EVIDENCE/report.json"
