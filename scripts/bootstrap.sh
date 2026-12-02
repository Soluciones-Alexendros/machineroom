#!/usr/bin/env bash
# Download, authenticate, install and verify an immutable machineroom release.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
VERSION=""
HARNESS=""
TARGET_INPUT=""
DRY_RUN=false
JSON_OUT=false
REPOSITORY="${MR_BOOTSTRAP_REPOSITORY:-${AW_BOOTSTRAP_REPOSITORY:-Soluciones-Alexendros/machineroom}}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --harness) HARNESS="${2:-}"; shift 2 ;;
    --target) TARGET_INPUT="${2:-}"; shift 2 ;;
    --dry-run) DRY_RUN=true; shift ;;
    --json) JSON_OUT=true; shift ;;
    --help|-h)
      echo "Usage: bash scripts/bootstrap.sh --version X.Y.Z --harness pi|cursor|opencode --target DIR [--dry-run] [--json]"
      exit 0
      ;;
    *) echo "ERROR: unknown argument: $1" >&2; exit 2 ;;
  esac
done

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "ERROR: --version must be an exact SemVer release" >&2
  exit 2
fi
if [[ "$HARNESS" != "pi" && "$HARNESS" != "cursor" && "$HARNESS" != "opencode" ]]; then
  echo "ERROR: --harness pi|cursor|opencode required" >&2
  exit 2
fi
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
if [[ "$HARNESS" == "pi" ]] && ! command -v pi >/dev/null 2>&1; then
  echo "not_run: Pi binary not found" >&2
  exit 3
fi

WORK=$(mktemp -d /tmp/machineroom-bootstrap-XXXXXX)
chmod 700 "$WORK"
INSTALLED=""
on_exit() {
  local rc=$?
  trap - EXIT
  if [[ "$rc" -ne 0 ]]; then
    set +e
    if [[ "$INSTALLED" == "pi" ]]; then
      pi remove "$PACKAGE" >>"$WORK/rollback.log" 2>&1
    elif [[ "$INSTALLED" == "cursor" ]]; then
      bash "$PACKAGE/scripts/install.sh" --harness cursor --components full --target "$TARGET" --uninstall --yes >>"$WORK/rollback.log" 2>&1
    elif [[ "$INSTALLED" == "opencode" ]]; then
      bash "$PACKAGE/scripts/install.sh" --harness opencode --target "$TARGET" --uninstall --yes >>"$WORK/rollback.log" 2>&1
    fi
    if [[ "$JSON_OUT" == true ]]; then
      report_json failed
    else
      echo "ERROR: bootstrap failed; owned installation rollback attempted when applicable" >&2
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
# Older releases still declare the doctor's dependencies in the dev group.
GROUP_ARGS=()
if [[ -f "$PACKAGE/machineroom" ]]; then GROUP_ARGS=(--no-dev); fi
mkdir -p "$TARGET"

case "$HARNESS" in
  pi)
    pi install "$PACKAGE" >"$WORK/install.log" 2>&1
    INSTALLED="pi"
    mkdir -p "$WORK/doctor-home"
    uv run --project "$PACKAGE/tools" --frozen "${GROUP_ARGS[@]}" python "$PACKAGE/tools/harness/doctor.py" --harness pi --native \
      --source "$PACKAGE" --target "$TARGET" --expected-version "$VERSION" \
      --home "$WORK/doctor-home" --json >"$WORK/doctor.json"
    ;;
  opencode)
    bash "$PACKAGE/scripts/install.sh" --harness opencode --target "$TARGET" --yes --json >"$WORK/install.log"
    INSTALLED="opencode"
    uv run --project "$PACKAGE/tools" --frozen "${GROUP_ARGS[@]}" python "$PACKAGE/tools/harness/doctor.py" --harness opencode \
      --source "$PACKAGE" --target "$TARGET" --expected-version "$VERSION" --home "$WORK/doctor-home" --json >"$WORK/doctor.json"
    ;;
  cursor)
    bash "$PACKAGE/scripts/install.sh" --harness cursor --components full \
      --target "$TARGET" --yes --json >"$WORK/install.log"
    INSTALLED="cursor"
    mkdir -p "$WORK/doctor-home"
    uv run --project "$PACKAGE/tools" --frozen "${GROUP_ARGS[@]}" python "$PACKAGE/tools/harness/doctor.py" --harness cursor --full \
      --source "$PACKAGE" --target "$TARGET" --expected-version "$VERSION" \
      --home "$WORK/doctor-home" --json >"$WORK/doctor.json"
    ;;
esac
python3 - "$WORK/doctor.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
if report.get("outcome") != "pass":
    print(f"doctor failed: {report.get('reasons')}", file=sys.stderr)
    raise SystemExit(1)
PY
