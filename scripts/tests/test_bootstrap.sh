#!/usr/bin/env bash
# End-to-end bootstrap tests with a local release fixture; no network or real release.
# Fixture is built with `git archive HEAD` so it matches a published tarball layout.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(git -C "$ROOT" show HEAD:package.json | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])')
TMP=$(mktemp -d /tmp/machineroom-bootstrap-test-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
RELEASE="$TMP/release"
PACKAGE_ROOT="$TMP/package"
PACKAGE="$PACKAGE_ROOT/machineroom-${VERSION}"
mkdir -p "$PACKAGE_ROOT" "$RELEASE" "$TMP/bin"
git -C "$ROOT" archive --format=tar --prefix="machineroom-${VERSION}/" HEAD | tar -x -C "$PACKAGE_ROOT"
# Overlay working-tree harness so uncommitted doctor/runtime fixes are in the fixture.
cp -a "$ROOT/tools/harness/." "$PACKAGE/tools/harness/"
cp -a "$ROOT/tools/structured_failure.py" "$PACKAGE/tools/structured_failure.py"
mkdir -p "$PACKAGE/scripts"
cp "$ROOT/tools/contracts/plan.py" "$PACKAGE/tools/contracts/"
cp "$ROOT/tools/orchestrator/"{runner,verifiers,worktrees}.py "$PACKAGE/tools/orchestrator/"
cp "$ROOT/machineroom" "$PACKAGE/"
cp "$ROOT/machineroom-install" "$PACKAGE/"
cp "$ROOT/tools/"{operator_cli.py,operator_routines.py,pyproject.toml,uv.lock} "$PACKAGE/tools/"
cp -a "$ROOT/scripts/runtime-sync.sh" "$PACKAGE/scripts/runtime-sync.sh"
if ! command -v cargo >/dev/null 2>&1; then
  echo "not_run: cargo not on PATH for the native bootstrap lane" >&2
  exit 3
fi
cargo build --release --manifest-path "$ROOT/runtime/Cargo.toml" >/dev/null 2>&1
mkdir -p "$PACKAGE/bin"
cp "$ROOT/runtime/target/release/mr" "$PACKAGE/bin/mr"
cp "$ROOT/runtime/target/release/mr-mcp" "$PACKAGE/bin/mr-mcp"
tar --format=gnu -cf "$TMP/machineroom-${VERSION}.tar" -C "$PACKAGE_ROOT" "machineroom-${VERSION}"
PYTHONPATH="$PACKAGE/tools" python3 -m harness.bootstrap "$TMP/machineroom-${VERSION}.tar" "$VERSION" --append-lock
gzip -n "$TMP/machineroom-${VERSION}.tar"
mv "$TMP/machineroom-${VERSION}.tar.gz" "$RELEASE/"
(
  cd "$RELEASE"
  sha256sum "machineroom-${VERSION}.tar.gz" > SHA256SUMS
)

cat >"$TMP/bin/gh" <<'PY'
#!/usr/bin/env python3
import os, shutil, sys
from pathlib import Path
args = sys.argv[1:]
if args[0] == "release" and args[1] == "download":
    destination = Path(args[args.index("--dir") + 1])
    for name in os.environ["AW_BOOTSTRAP_RELEASE_DIR"].split(os.pathsep):
        source = Path(name)
        for item in source.iterdir():
            if item.is_file():
                shutil.copyfile(item, destination / item.name)
    raise SystemExit(0)
if args[0] == "attestation" and args[1] == "verify":
    raise SystemExit(1 if os.environ.get("AW_FIXTURE_ATTESTATION_FAIL") == "1" else 0)
raise SystemExit(2)
PY
chmod +x "$TMP/bin/gh"
UV_PYTHON=$(python3 -c 'import sys; print(sys._base_executable)')
export UV_PYTHON
export XDG_CACHE_HOME="$TMP/cache"
export XDG_DATA_HOME="$TMP/data"
export PATH="$TMP/bin:$PATH"
export MR_BOOTSTRAP_REPOSITORY="fixture/machineroom"
export AW_BOOTSTRAP_RELEASE_DIR="$RELEASE"

DRY_TARGET="$TMP/dry-target"
DRY=$(bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor --target "$DRY_TARGET" --dry-run --json)
echo "$DRY" | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["status"]=="simulated" and d["dry_run"] is True'
test ! -e "$DRY_TARGET"

mkdir -p "$TMP/home-codex" "$TMP/home-grok"
if ! command -v codex >/dev/null 2>&1; then
  echo "not_run: Codex binary not found — skipping Codex bootstrap lane"
else
  HOME="$TMP/home-codex" bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness codex \
    --target "$TMP/project-codex" --json >"$TMP/codex.json"
  python3 - "$TMP/codex.json" <<'PY'
import json,sys
result=json.load(open(sys.argv[1]))
assert result["status"]=="installed" and result["doctor"]=="pass", result
print("bootstrap Codex + verify: PASS")
PY
  test -d "$TMP/project-codex/.agents/skills/project-status" \
    || test -d "$TMP/project-codex/.codex/skills/project-status"
fi

HOME="$TMP/home-grok" bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor \
  --target "$TMP/project-cursor" --json >"$TMP/cursor.json"
python3 - "$TMP/cursor.json" <<'PY'
import json,sys
result=json.load(open(sys.argv[1]))
assert result["status"]=="installed" and result["doctor"]=="pass", result
print("bootstrap Grok Build full + verify: PASS")
PY

test -r "$TMP/project-cursor/.cursor/skills/project-status/SKILL.md"
(cd "$TMP" && HOME="$TMP/home-grok" bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor --target "$TMP/project-cursor" --json >/dev/null)

CLI="$TMP/home-grok/.machineroom/bin/mr"
"$CLI" --version >/dev/null
touch "$TMP/project-cursor/.cursor/foreign"
# Upgrade to a different signed-fixture version after the first process exited.
NEXT_VERSION="${VERSION}-fixture.1"
NEXT="$PACKAGE_ROOT/machineroom-$NEXT_VERSION"
cp -a "$PACKAGE" "$NEXT"
python3 - "$NEXT" "$NEXT_VERSION" <<'PYUP'
import json, sys
from pathlib import Path
for name in ("package.json", ".cursor-plugin/plugin.json"):
    path = Path(sys.argv[1]) / name
    data = json.loads(path.read_text())
    data["version"] = sys.argv[2]
    path.write_text(json.dumps(data))
PYUP
UPGRADE="$TMP/upgrade"
mkdir "$UPGRADE"
tar --format=gnu -cf "$TMP/machineroom-$NEXT_VERSION.tar" -C "$PACKAGE_ROOT" "machineroom-$NEXT_VERSION"
PYTHONPATH="$NEXT/tools" python3 -m harness.bootstrap "$TMP/machineroom-$NEXT_VERSION.tar" "$NEXT_VERSION" --append-lock
gzip -n "$TMP/machineroom-$NEXT_VERSION.tar"
mv "$TMP/machineroom-$NEXT_VERSION.tar.gz" "$UPGRADE/"
(cd "$UPGRADE" && sha256sum "machineroom-$NEXT_VERSION.tar.gz" > SHA256SUMS)
AW_BOOTSTRAP_RELEASE_DIR="$UPGRADE" HOME="$TMP/home-grok" bash "$ROOT/scripts/bootstrap.sh" --version "$NEXT_VERSION" --harness cursor --target "$TMP/project-cursor" --json >"$TMP/upgrade.json"
HOME="$TMP/home-grok" "$CLI" doctor --fast --runtime "$TMP/home-grok/.machineroom" --json >"$TMP/upgraded.json"
python3 - "$TMP/upgraded.json" "$NEXT_VERSION" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["version"] == sys.argv[2], d
PY
test "$(cmp "$TMP/project-cursor/.cursor/skills/project-status/SKILL.md" "$TMP/home-grok/.machineroom/skills/project-status/SKILL.md")" = ""
test -r "$TMP/project-cursor/.cursor/skills/project-status/SKILL.md"
HOME="$TMP/home-grok" "$CLI" uninstall --harness grok-build --repo "$TMP/project-cursor" --json >/dev/null
test -f "$TMP/project-cursor/.cursor/foreign"
test ! -e "$TMP/project-cursor/.cursor/skills/project-status"

# Checksum mismatch must stop before target installation.
BAD_SUM="$TMP/bad-sum"
cp -a "$RELEASE" "$BAD_SUM"
printf 'tampered' >> "$BAD_SUM/machineroom-${VERSION}.tar.gz"
if AW_BOOTSTRAP_RELEASE_DIR="$BAD_SUM" bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor \
  --target "$TMP/bad-sum-target" --json >/dev/null 2>&1; then
  echo "FAIL: checksum mismatch accepted"; exit 1
fi
test ! -e "$TMP/bad-sum-target/.cursor"

# Attestation denial must stop before target installation.
if AW_FIXTURE_ATTESTATION_FAIL=1 bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor \
  --target "$TMP/denied-target" --json >/dev/null 2>&1; then
  echo "FAIL: attestation denial accepted"; exit 1
fi
test ! -e "$TMP/denied-target/.cursor"

# Hostile archive with valid checksum must be rejected by the confined extractor.
HOSTILE="$TMP/hostile"
cp -a "$RELEASE" "$HOSTILE"
python3 - "$HOSTILE/machineroom-${VERSION}.tar.gz" <<'PY'
import io, sys, tarfile
path=sys.argv[1]
with tarfile.open(path, "w:gz") as archive:
    info=tarfile.TarInfo("../escape.txt")
    payload=b"escape"
    info.size=len(payload)
    archive.addfile(info, io.BytesIO(payload))
PY
(
  cd "$HOSTILE"
  sha256sum "machineroom-${VERSION}.tar.gz" > SHA256SUMS
)
if AW_BOOTSTRAP_RELEASE_DIR="$HOSTILE" bash "$ROOT/scripts/bootstrap.sh" --version "$VERSION" --harness cursor \
  --target "$TMP/hostile-target" --json >/dev/null 2>&1; then
  echo "FAIL: hostile archive accepted"; exit 1
fi
test ! -e "$TMP/hostile-target/.cursor"

# Incomplete payload: drop a PAYLOAD_FILES member and expect install_verified-style failure
# when syncing via the current harness (controlled failure, not a traceback).
INCOMPLETE="$TMP/incomplete-package/machineroom-${VERSION}"
mkdir -p "$TMP/incomplete-package"
git -C "$ROOT" archive --format=tar --prefix="machineroom-${VERSION}/" HEAD | tar -x -C "$TMP/incomplete-package"
rm -f "$INCOMPLETE/tools/structured_failure.py"
set +e
INCOMPLETE_ERR=$(
  PYTHONPATH="$ROOT/tools" python3 - <<PY
from pathlib import Path
from harness.runtime import InstallFailure, require_payload_present
try:
    require_payload_present(Path("$INCOMPLETE"), origin="release:$VERSION")
except InstallFailure as exc:
    print(exc.detail)
    raise SystemExit(1)
raise SystemExit(0)
PY
)
INCOMPLETE_RC=$?
set -e
test "$INCOMPLETE_RC" -ne 0
echo "$INCOMPLETE_ERR" | grep -q "tools/structured_failure.py"
echo "$INCOMPLETE_ERR" | grep -q "release $VERSION"
echo "incomplete payload detection: PASS"

echo "bootstrap tests OK"
