#!/usr/bin/env bash
# Builds release-shaped payloads A and B from the committed checkout, the same
# way the `e2e-install-matrix` CI job does, so the install tests run locally
# (Omarchy/Arch or any Linux x86_64) without a published release.
#
#   OUT/bin/{mr,mr-mcp}   runtime binaries (host target, release profile)
#   OUT/payload-a         `git archive HEAD` + bin/ + machineroom.lock (version X.Y.Z)
#   OUT/payload-b         same tree bumped to X.Y.(Z+1), for update/rollback
#
# Usage: build_local_payloads.sh --out DIR
# Only committed files enter the payload: uncommitted changes are reported and
# left out. Exit: 0 ok · 1 failure · 2 usage · 3 not_run (cargo/git/python3 missing).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) OUT="${2:-}"; shift 2 ;;
    -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
    *) printf 'unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
[ -n "$OUT" ] || { sed -n '2,13p' "$0" >&2; exit 2; }

for tool in cargo git python3 tar; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    printf 'not_run: %s not on PATH\n' "$tool" >&2
    exit 3
  fi
done

cd "$ROOT"
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  echo "aviso: hay cambios sin commit; el payload usa solo HEAD ($(git rev-parse --short HEAD))" >&2
fi

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cargo build --locked --release --quiet --manifest-path runtime/Cargo.toml --bin mr --bin mr-mcp
mkdir -p "$OUT/bin"
install -m 0755 runtime/target/release/mr runtime/target/release/mr-mcp "$OUT/bin/"

rm -rf "$OUT/payload-a" "$OUT/payload-b"
mkdir -p "$OUT/payload-a/bin"
git archive HEAD | tar -x -C "$OUT/payload-a"
cp "$OUT/bin/mr" "$OUT/bin/mr-mcp" "$OUT/payload-a/bin/"
"$OUT/bin/mr" release lock --root "$OUT/payload-a" >/dev/null

python3 - "$OUT" <<'PY'
import json, re, shutil, sys
from pathlib import Path

out = Path(sys.argv[1])
base = out / "payload-a"
version_a = json.loads((base / "package.json").read_text())["version"]
newer = out / "payload-b"
shutil.copytree(base, newer, symlinks=True)
major, minor, patch = (int(part) for part in version_a.split("."))
version_b = f"{major}.{minor}.{patch + 1}"
for name in ("package.json", ".cursor-plugin/plugin.json"):
    path = newer / name
    data = json.loads(path.read_text())
    data["version"] = version_b
    path.write_text(json.dumps(data, indent=2) + "\n")
manifest = newer / "runtime/Cargo.toml"
manifest.write_text(
    re.sub(r'(?m)^version = "[^"]+"', f'version = "{version_b}"', manifest.read_text(), count=1)
)
lock = newer / "runtime/Cargo.lock"
lock.write_text(
    re.sub(
        r'(name = "machineroom-runtime"\nversion = ")[^"]+(")',
        rf"\g<1>{version_b}\g<2>",
        lock.read_text(),
        count=1,
    )
)
print(f"payload A={version_a} payload B={version_b}")
PY
"$OUT/bin/mr" release lock --root "$OUT/payload-b" >/dev/null
echo "payloads listos en $OUT"
