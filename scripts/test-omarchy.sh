#!/usr/bin/env bash
# Runs every automated MachineRoom test on a local Omarchy/Arch machine, one
# stage after another, and writes a summary with pass / fail / not_run per stage.
#
# Usage: bash scripts/test-omarchy.sh [--quick] [--only a,b] [--skip a,b]
#                                     [--out DIR] [--no-gui] [--list]
#   --quick   skips the slow stages (e2e-matrix, coexistence, native-*)
#   --only    runs only these stages (ids from --list); --skip leaves them out
#   --out     evidence directory (default: $XDG_STATE_HOME/machineroom/omarchy-tests/<date>)
#   --no-gui  panel-desktop tests only the CLI (no window)
#
# Nothing here writes to your real HOME or agent configuration: install tests use
# throwaway HOME/XDG directories and the panel test isolates its cache and config.
# It does write inside the checkout (uv sync, npm ci, cargo target/).
#
# Exit: 0 every stage passed · 1 some stage failed · 3 nothing failed but some
# stage is not_run/blocked (a missing dependency is never a pass) · 2 usage.
set -uo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT" || exit 2

ALL_STAGES=(deps setup static python runtime smoke panel-unit panel-frontend payload
  single-install e2e-matrix claude-install coexistence native-claude native-grok
  native-opencode panel-build panel-desktop installed)
SLOW_STAGES=" e2e-matrix coexistence native-claude native-grok native-opencode "
declare -A DESCRIPTION=(
  [deps]="Dependencias de Arch/Omarchy (comandos y paquetes de pacman)"
  [setup]="uv sync y npm ci en el checkout"
  [static]="Validación canónica sin pytest, prettier y mypy"
  [python]="pytest de tools/ y de los scripts de skills (make test)"
  [runtime]="cargo test del runtime mr"
  [smoke]="Smoke del runtime con fixture (scripts/smoke.sh)"
  [panel-unit]="cargo test del panel (clasificación, planificador, acciones, escritorio)"
  [panel-frontend]="Frontend del panel con Playwright/Chromium"
  [payload]="Payloads A y B de release desde HEAD"
  [single-install]="Instalación única para los tres agentes en un HOME desechable"
  [e2e-matrix]="install → corrupt → repair → update → rollback → uninstall por arnés"
  [claude-install]="Claude Code: instalación, doctor, repair, MCP y paridad de mr run"
  [coexistence]="Convivencia de superficies .claude, .grok y .cursor"
  [native-claude]="Claude Code real descubre el catálogo (nivel B)"
  [native-grok]="Grok Build real descubre el catálogo (nivel B)"
  [native-opencode]="OpenCode real descubre el catálogo (nivel B)"
  [panel-build]="Compilar el panel Tauri 2 en release"
  [panel-desktop]="Panel real: CLI, ventana, Hyprland, instancia única y rojo"
  [installed]="Solo lectura: mr doctor de la instalación real de esta máquina"
)

QUICK=0
NO_GUI=0
ONLY=""
SKIP=""
OUT=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --quick) QUICK=1; shift ;;
    --no-gui) NO_GUI=1; shift ;;
    --only) ONLY=",${2:-},"; shift 2 ;;
    --skip) SKIP=",${2:-},"; shift 2 ;;
    --out) OUT="${2:-}"; shift 2 ;;
    --list)
      for s in "${ALL_STAGES[@]}"; do printf '%-16s %s\n' "$s" "${DESCRIPTION[$s]}"; done
      exit 0 ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    *) printf 'argumento desconocido: %s\n' "$1" >&2; exit 2 ;;
  esac
done

STATE=${XDG_STATE_HOME:-$HOME/.local/state}
OUT=${OUT:-$STATE/machineroom/omarchy-tests/$(date +%Y%m%d-%H%M%S)}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
STAGE_DIR="$OUT/stage"
SUMMARY="$OUT/summary.md"
declare -A RESULT REASON SECONDS_TAKEN

selected() {
  local s="$1"
  if [ -n "$ONLY" ]; then [[ "$ONLY" == *",$s,"* ]]; return; fi
  [[ "$SKIP" == *",$s,"* ]] && return 1
  [ "$QUICK" = 1 ] && [[ "$SLOW_STAGES" == *" $s "* ]] && return 1
  return 0
}

# run_stage <id> <function>: rc 0 pass, 3 not_run, anything else fail.
run_stage() {
  local id="$1" fn="$2" log="$OUT/$1.log" start rc
  if ! selected "$id"; then
    RESULT[$id]=skipped
    REASON[$id]="no seleccionada"
    return
  fi
  printf '▶ %-16s %s\n' "$id" "${DESCRIPTION[$id]}"
  start=$SECONDS
  ( set -o pipefail; "$fn" ) >"$log" 2>&1
  rc=$?
  SECONDS_TAKEN[$id]=$((SECONDS - start))
  case "$rc" in
    0) RESULT[$id]=pass ;;
    3) RESULT[$id]=not_run ;;
    *) RESULT[$id]=fail ;;
  esac
  REASON[$id]=$(grep -E '^(not_run:|blocked:|ERROR|FAIL|  FAIL|  remedio:|\[warn\] Code style|test result: FAILED)' "$log" | tail -1 | cut -c1-140)
  [ -z "${REASON[$id]}" ] && [ "$rc" != 0 ] && REASON[$id]=$(tail -1 "$log" | cut -c1-140)
  printf '  %-8s %4ss  %s\n' "${RESULT[$id]}" "${SECONDS_TAKEN[$id]}" "${REASON[$id]}"
}

blocked_by() { # blocked_by <id> <dependency>
  if [ "${RESULT[$2]:-}" != pass ]; then
    echo "not_run: depende de la etapa $2 (${RESULT[$2]:-no ejecutada})"
    return 0
  fi
  return 1
}

# ---------- stages ----------

stage_deps() {
  local missing=() pkgs=() tool
  for tool in git make bash python3 uv cargo rustc node npm jq tar sha256sum timeout; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
  done
  echo "comandos que faltan: ${missing[*]:-ninguno}"
  if command -v pacman >/dev/null 2>&1; then
    for p in base-devel git make jq rustup uv nodejs npm python webkit2gtk-4.1 gtk3 librsvg \
      libayatana-appindicator xdotool; do
      if ! pacman -Qq "$p" >/dev/null 2>&1 && ! pacman -Qqg "$p" >/dev/null 2>&1; then
        pkgs+=("$p")
      fi
    done
    # A tool already on PATH (mise, rustup, ~/.local/bin) satisfies its package.
    local -A provides=([git]=git [make]=make [jq]=jq [uv]=uv [nodejs]=node [npm]=npm
      [python]=python3 [rustup]=cargo)
    local kept=()
    for p in "${pkgs[@]}"; do
      if [ -n "${provides[$p]:-}" ] && command -v "${provides[$p]}" >/dev/null 2>&1; then continue; fi
      kept+=("$p")
    done
    pkgs=("${kept[@]}")
    # rustup and rust conflict: either one is fine.
    if [[ " ${pkgs[*]} " == *" rustup "* ]] && pacman -Qq rust >/dev/null 2>&1; then
      pkgs=("${pkgs[@]/rustup/}")
    fi
    mapfile -t pkgs < <(printf '%s\n' "${pkgs[@]}" | sed '/^$/d')
    echo "paquetes de pacman que faltan: ${pkgs[*]:-ninguno}"
    [ "${#pkgs[@]}" -gt 0 ] && echo "  remedio: sudo pacman -S --needed ${pkgs[*]}"
  else
    echo "aviso: no hay pacman; esto no es Arch/Omarchy, solo se comprueban comandos"
  fi
  echo "sesión: XDG_CURRENT_DESKTOP=${XDG_CURRENT_DESKTOP:-?} WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-} HYPRLAND=${HYPRLAND_INSTANCE_SIGNATURE:+sí}"
  for agent in claude grok opencode; do
    printf 'agente %-9s %s\n' "$agent" "$(command -v "$agent" || echo 'no está en PATH')"
  done
  [ "${#missing[@]}" -eq 0 ] && [ "${#pkgs[@]}" -eq 0 ] || return 1
}

stage_setup() {
  uv sync --project tools --frozen || return 1
  if [ ! -x node_modules/.bin/prettier ]; then npm ci --no-audit --no-fund || return 1; fi
}

stage_static() {
  local rc=0
  # deps already checked the toolchain; `gh` is not needed for validation.
  MR_PREFLIGHT_SKIP=1 uv run --project tools bash run-validation.sh --skip-pytest || rc=1
  node_modules/.bin/prettier --config config/prettierrc.json --check . || rc=1
  npm run --silent typecheck || rc=1
  return "$rc"
}

stage_python() { make test; }
stage_runtime() { cargo test --locked --manifest-path runtime/Cargo.toml; }
stage_smoke() { MR_SMOKE_FIXTURE=1 bash scripts/smoke.sh; }
stage_panel_unit() { cargo test --locked --manifest-path ui/src-tauri/Cargo.toml; }

stage_panel_frontend() {
  local node_path
  node_path="$ROOT/node_modules:$(npm root -g 2>/dev/null)"
  if ! NODE_PATH="$node_path" node -e 'require("playwright")' 2>/dev/null; then
    echo "not_run: falta playwright (npm i -g playwright && npx playwright install chromium)"
    return 3
  fi
  NODE_PATH="$node_path" node --test ui/tests/*.test.mjs
}

stage_payload() { bash scripts/tests/build_local_payloads.sh --out "$STAGE_DIR"; }

stage_single_install() {
  blocked_by single-install payload && return 3
  rm -rf "$STAGE_DIR/work-single"
  bash scripts/tests/test_single_install.sh --binaries "$STAGE_DIR/bin" \
    --payload "$STAGE_DIR/payload-a" --work "$STAGE_DIR/work-single"
}

stage_e2e_matrix() {
  blocked_by e2e-matrix payload && return 3
  local harness rc=0
  for harness in grok-build codex opencode; do
    echo "--- $harness"
    rm -rf "$STAGE_DIR/work-$harness"
    E2E_DISTRO=omarchy bash scripts/tests/test_e2e_install_matrix.sh \
      --binaries "$STAGE_DIR/bin" --payload-a "$STAGE_DIR/payload-a" \
      --payload-b "$STAGE_DIR/payload-b" --harness "$harness" \
      --work "$STAGE_DIR/work-$harness" || rc=1
  done
  return "$rc"
}

stage_claude_install() {
  blocked_by claude-install payload && return 3
  rm -rf "$STAGE_DIR/work-claude"
  MR_BIN="$STAGE_DIR/bin/mr" bash scripts/tests/test_claude_install.sh \
    --binaries "$STAGE_DIR/bin" --payload "$STAGE_DIR/payload-a" --work "$STAGE_DIR/work-claude"
}

stage_coexistence() {
  blocked_by coexistence payload && return 3
  MR_BIN="$STAGE_DIR/bin/mr" bash scripts/tests/test_coexistence_matrix.sh
}

stage_native_claude() {
  blocked_by native-claude payload && return 3
  bash scripts/tests/test_claude_native.sh --binaries "$STAGE_DIR/bin" --payload "$STAGE_DIR/payload-a"
}
stage_native_grok() { bash scripts/tests/test_grok_native.sh; }
# Running this script is the explicit opt-in that the OpenCode lane asks for.
stage_native_opencode() { MR_OPENCODE_NATIVE_OPT_IN=1 bash scripts/tests/test_opencode_native.sh; }

stage_panel_build() { cargo build --locked --release --manifest-path ui/src-tauri/Cargo.toml; }

stage_panel_desktop() {
  blocked_by panel-desktop panel-build && return 3
  local args=(--panel "$ROOT/ui/src-tauri/target/release/machineroom-panel")
  [ "$NO_GUI" = 1 ] && args+=(--cli-only)
  PANEL_DESKTOP_LOG="$OUT/panel-desktop.panel.log" bash scripts/tests/test_panel_desktop.sh "${args[@]}"
}

stage_installed() {
  local runtime="${MACHINEROOM_RUNTIME:-${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current}"
  if [ ! -x "$runtime/bin/mr" ]; then
    echo "not_run: MachineRoom no está instalado en $runtime (ver docs/install.md)"
    return 3
  fi
  local rc=0
  "$runtime/bin/mr" --version
  "$runtime/bin/mr" doctor --fast --runtime "$runtime" --json || rc=1
  "$runtime/bin/mr" doctor --harness all --user --source "$runtime" --json || rc=1
  return "$rc"
}

# ---------- run ----------

echo "MachineRoom — pruebas locales en Omarchy ($(git rev-parse --short HEAD 2>/dev/null || echo '?'))"
echo "evidencia: $OUT"
for id in "${ALL_STAGES[@]}"; do
  run_stage "$id" "stage_${id//-/_}"
done

{
  echo "# Pruebas locales de MachineRoom"
  echo
  echo "- Commit: \`$(git rev-parse HEAD 2>/dev/null || echo '?')\`"
  echo "- Fecha: $(date -Iseconds)"
  echo "- Máquina: $(uname -srm); $(. /etc/os-release 2>/dev/null && echo "$PRETTY_NAME")"
  echo "- Sesión: ${XDG_CURRENT_DESKTOP:-?} ${WAYLAND_DISPLAY:+(Wayland)}"
  echo
  echo "| Etapa | Resultado | Segundos | Motivo |"
  echo "| ----- | --------- | -------- | ------ |"
  for id in "${ALL_STAGES[@]}"; do
    echo "| \`$id\` | ${RESULT[$id]} | ${SECONDS_TAKEN[$id]:-} | ${REASON[$id]//|/\\|} |"
  done
} >"$SUMMARY"

fails=0
not_run=0
for id in "${ALL_STAGES[@]}"; do
  case "${RESULT[$id]}" in
    fail) fails=$((fails + 1)) ;;
    not_run) not_run=$((not_run + 1)) ;;
  esac
done
echo
echo "resumen: $SUMMARY"
if [ "$fails" -gt 0 ]; then
  echo "RESULTADO: fail ($fails etapas con fallo, $not_run sin ejecutar)"
  exit 1
fi
if [ "$not_run" -gt 0 ]; then
  echo "RESULTADO: not_run ($not_run etapas sin ejecutar; no es un pass)"
  exit 3
fi
echo "RESULTADO: pass"
