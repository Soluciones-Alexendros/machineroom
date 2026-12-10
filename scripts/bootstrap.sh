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
export MR_BOOTSTRAP_REPOSITORY="$REPOSITORY"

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
TARGET=$(realpath -m -- "$TARGET_INPUT")
case "$TARGET" in
  /|/etc|/usr|/var|/root) echo "ERROR: privileged target rejected: $TARGET" >&2; exit 3 ;;
esac

NEW="mr install --version $VERSION --harness $HARNESS --repo $TARGET"
if [[ "$DRY_RUN" == true ]]; then NEW+=" --dry-run"; fi
if [[ "$JSON_OUT" == true ]]; then NEW+=" --json"; fi
printf "deprecated: use '%s' (legacy entry point; removed in v12)\n" "$NEW" >&2
if [[ "${MR_SHIM_STRICT:-0}" == "1" ]]; then
  printf "MR_SHIM_STRICT=1: run '%s' instead of this shim\n" "$NEW" >&2
  exit 2
fi

report_json() {
  local status=$1
  local extra=""
  if [[ "$status" == "simulated" ]]; then
    extra=',"dry_run":true'
  fi
  if [[ "$status" == "installed" ]]; then
    extra=',"doctor":"pass"'
    if [[ -n "${PACKAGE:-}" && -f "$PACKAGE/machineroom" ]]; then
      extra+=",\"cli\":\"$PACKAGE/machineroom\""
    fi
  fi
  printf '{"status":"%s","version":"%s","harness":"%s","target":"%s"%s}\n' \
    "$status" "$VERSION" "$HARNESS" "$TARGET" "$extra"
}

if [[ "$DRY_RUN" == true ]]; then
  if [[ "$JSON_OUT" == true ]]; then
    report_json simulated
  else
    echo "dry-run: would download, verify and install machineroom $VERSION into $TARGET for $HARNESS"
  fi
  exit 0
fi

for dependency in gh tar sha256sum realpath; do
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
      if [[ "$rc" -eq 3 ]]; then
        report_json not_run
      else
        report_json failed
      fi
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
EXTRACT="$WORK"
# Structural checks before unpacking; authenticity is verified below or by `mr`.
if tar -tzf "$ARCHIVE" | grep -Eq '(^/|(^|/)\.\.(/|$))'; then
  echo "ERROR: unsafe archive path" >&2
  exit 1
fi
if tar -tvzf "$ARCHIVE" | awk 'substr($1,1,1) !~ /^[-d]$/ {found=1} END {exit !found}'; then
  echo "ERROR: archive contains a link or special file" >&2
  exit 1
fi
tar --same-permissions -xzf "$ARCHIVE" -C "$EXTRACT"
PACKAGE="$EXTRACT/machineroom-${VERSION}"
test -d "$PACKAGE"

if [[ -x "$PACKAGE/bin/mr" ]]; then
  # Native release path: the shared Rust verifier authenticates the archive digest,
  # the SHA256SUMS entry, the attestation and the whole payload inventory before
  # `mr install` creates any activation state.
  "$PACKAGE/bin/mr" validate --release "$PACKAGE" --json >"$WORK/verify-release.json"
  "$PACKAGE/bin/mr" install --source "$PACKAGE" --version "$VERSION" --json >"$WORK/runtime.json"
  mkdir -p "$TARGET"
  if ! command -v python3 >/dev/null 2>&1 || ! command -v uv >/dev/null 2>&1; then
    echo "not_run: mr installs the runtime but harness linking needs python3+uv (#179)" >&2
    exit 3
  fi
  export PYTHONDONTWRITEBYTECODE=1
  export UV_PROJECT_ENVIRONMENT="$WORK/doctor-env"

  # 1. Runtime already materialised by mr install (step above).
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
else
  # Development fixtures that predate the Rust binary keep the reference path.
  # There is no `mr` in the archive, so verification stays in shell for this lane.
  (
    cd "$WORK"
    sha256sum -c SHA256SUMS
  ) >"$WORK/checksum.log" 2>&1
  gh attestation verify "$ARCHIVE" -R "$REPOSITORY" >"$WORK/attestation.log" 2>&1
  mkdir -p "$TARGET"
  for dependency in python3 uv; do
    if ! command -v "$dependency" >/dev/null 2>&1; then
      echo "not_run: required dependency not found: $dependency" >&2
      exit 3
    fi
  done
  STORE="${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/releases"
  export PYTHONDONTWRITEBYTECODE=1
  PACKAGE=$(PYTHONPATH="$ROOT/tools" python3 -m harness.bootstrap "$ARCHIVE" "$STORE" --persist-version "$VERSION")
  export UV_PROJECT_ENVIRONMENT="$WORK/doctor-env"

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
fi
