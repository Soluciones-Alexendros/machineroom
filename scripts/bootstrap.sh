#!/usr/bin/env bash
# Download, authenticate, install and verify an immutable machineroom release.
# Supported harnesses: grok-build | codex | opencode (Pi removed).
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
VERSION=""
HARNESS=""
TARGET_INPUT=""
DRY_RUN=false
JSON_OUT=false
REPOSITORY="${MR_BOOTSTRAP_REPOSITORY:-Soluciones-Alexendros/machineroom}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --harness) HARNESS="${2:-}"; shift 2 ;;
    --target) TARGET_INPUT="${2:-}"; shift 2 ;;
    --dry-run) DRY_RUN=true; shift ;;
    --json) JSON_OUT=true; shift ;;
    --help|-h)
      echo "Usage: bash scripts/bootstrap.sh --version X.Y.Z --harness grok-build|codex|opencode --target DIR [--dry-run] [--json]"
      exit 0 ;;
    *) echo "ERROR: unknown argument: $1" >&2; exit 2 ;;
  esac
done

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "ERROR: --version must be an exact SemVer release" >&2
  exit 2
fi
case "$HARNESS" in
  cursor) HARNESS="grok-build" ;;
  pi) echo "ERROR: Pi is no longer supported; use grok-build, codex or opencode" >&2; exit 2 ;;
esac
case "$HARNESS" in
  grok-build|codex|opencode) ;;
  *) echo "ERROR: --harness grok-build|codex|opencode required" >&2; exit 2 ;;
esac
if [[ -z "$TARGET_INPUT" ]]; then
  echo "ERROR: --target DIR required" >&2
  exit 2
fi
if [[ "$TARGET_INPUT" == *..* ]]; then
  echo "ERROR: --target must not contain .." >&2
  exit 2
fi
TARGET=$(python3 -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).resolve())' "$TARGET_INPUT")
case "$TARGET" in
  /|/etc|/usr|/var|/root) echo "ERROR: privileged target rejected: $TARGET" >&2; exit 3 ;;
esac

report_json() {
  python3 - "$1" "$VERSION" "$HARNESS" "$TARGET" "${PACKAGE:-}" <<'PYJSON'
import json, sys
from pathlib import Path
status, version, harness, target, package = sys.argv[1:]
data = dict(status=status, version=version, harness=harness, target=target)
if status == "simulated":
    data["dry_run"] = True
if status == "installed":
    data["doctor"] = "pass"
    cli = Path(package) / "machineroom"
    if cli.is_file():
        data["cli"] = str(cli)
print(json.dumps(data))
PYJSON
}

if [[ "$DRY_RUN" == true ]]; then
  if [[ "$JSON_OUT" == true ]]; then
    report_json simulated
  else
    echo "dry-run: would download, verify and install machineroom $VERSION into $TARGET for $HARNESS"
  fi
  exit 0
fi

for dependency in gh python3 uv; do
  if ! command -v "$dependency" >/dev/null 2>&1; then
    echo "not_run: required dependency not found: $dependency" >&2
    exit 3
  fi
done

WORK=$(mktemp -d /tmp/machineroom-bootstrap-XXXXXX)
chmod 700 "$WORK"
INSTALLED=""
on_exit() {
  local rc=$?
  trap - EXIT
  if [[ "$rc" -ne 0 ]]; then
    set +e
    if [[ -n "$INSTALLED" && -f "$PACKAGE/machineroom-install" ]]; then
      bash "$PACKAGE/machineroom-install" harness-uninstall --harness "$INSTALLED" --repo "$TARGET" --json \
        >>"$WORK/rollback.log" 2>&1
    fi
    if [[ "$JSON_OUT" == true ]]; then
      report_json failed
    else
      echo "ERROR: bootstrap failed; owned harness rollback attempted when applicable" >&2
    fi
  else
    if [[ "$JSON_OUT" == true ]]; then
      report_json installed
    else
      echo "Installed and verified machineroom $VERSION ($HARNESS) at $TARGET"
      if [[ -x "$PACKAGE/machineroom" ]]; then echo "CLI: $PACKAGE/machineroom"; fi
    fi
  fi
  rm -rf "$WORK"
  exit "$rc"
}
trap 'on_exit $?' EXIT

ARCHIVE="$WORK/machineroom-${VERSION}.tar.gz"
gh release download "v${VERSION}" --repo "$REPOSITORY" \
  --pattern "machineroom-${VERSION}.tar.gz" --pattern "SHA256SUMS" --dir "$WORK" \
  >"$WORK/download.log" 2>&1
[[ -f "$ARCHIVE" && -f "$WORK/SHA256SUMS" ]]
(
  cd "$WORK"
  sha256sum -c SHA256SUMS
) >"$WORK/checksum.log" 2>&1
gh attestation verify "$ARCHIVE" -R "$REPOSITORY" >"$WORK/attestation.log" 2>&1
STORE="${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/releases"
export PYTHONDONTWRITEBYTECODE=1
PACKAGE=$(PYTHONPATH="$ROOT/tools" python3 -m harness.bootstrap "$ARCHIVE" "$STORE" --persist-version "$VERSION")
export UV_PROJECT_ENVIRONMENT="$WORK/doctor-env"
mkdir -p "$TARGET"

# 1. Materialise the single shared runtime at $HOME/.machineroom.
uv run --project "$PACKAGE/tools" --frozen --no-dev python "$PACKAGE/tools/harness/installer_cli.py" \
  runtime-install --version "$VERSION" --source "$PACKAGE" --json >"$WORK/runtime.json"

# 2. Link the requested harness to the runtime.
INSTALLED="$HARNESS"
uv run --project "$PACKAGE/tools" --frozen --no-dev python "$PACKAGE/tools/harness/installer_cli.py" \
  harness-install --harness "$HARNESS" --repo "$TARGET" --json >"$WORK/install.json"

# 3. Post-install verification (runtime + harness links).
uv run --project "$PACKAGE/tools" --frozen --no-dev python "$PACKAGE/tools/harness/installer_cli.py" \
  verify --harness "$HARNESS" --repo "$TARGET" --json >"$WORK/verify.json"
python3 - "$WORK/verify.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
if report.get("outcome") != "pass":
    print(f"verify failed: {report.get('checks')}", file=sys.stderr)
    raise SystemExit(1)
PY
