#!/usr/bin/env bash
# Desktop smoke of the built panel binary (`machineroom-panel`) against a fake
# runtime, with isolated XDG cache/config/state/data directories:
#
#   1. CLI, no display: --help, `status` without cache (text, waybar, bad format),
#      `autostart enable|status|disable` writes and removes the XDG entry.
#   2. Window (needs WAYLAND_DISPLAY or DISPLAY): the panel starts, runs
#      `mr doctor --harness all --user` and `mr doctor --fast`, saves the cache
#      and `status --format waybar` reports green/blue; a second launch does not
#      open a second instance; a failing doctor turns the panel red.
#   3. Hyprland (Omarchy): with HYPRLAND_INSTANCE_SIGNATURE and `hyprctl`, the
#      window shows up in `hyprctl clients` with class `machineroom-panel`.
#
# Usage: test_panel_desktop.sh [--panel BIN] [--cli-only]
# Exit: 0 pass · 1 failure · 2 usage · 3 not_run (no binary, no display, or a
# panel already running in this session). Never reports a skipped part as pass.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PANEL=""
CLI_ONLY=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --panel) PANEL="${2:-}"; shift 2 ;;
    --cli-only) CLI_ONLY=1; shift ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    *) printf 'unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
if [ -z "$PANEL" ]; then
  for candidate in "$ROOT/ui/src-tauri/target/release/machineroom-panel" \
    "$ROOT/ui/src-tauri/target/debug/machineroom-panel"; do
    if [ -x "$candidate" ]; then PANEL="$candidate"; break; fi
  done
fi
if [ -z "$PANEL" ] || [ ! -x "$PANEL" ]; then
  echo "not_run: no hay binario del panel (cargo build --release --manifest-path ui/src-tauri/Cargo.toml)" >&2
  exit 3
fi
command -v python3 >/dev/null 2>&1 || { echo "not_run: python3 missing" >&2; exit 3; }

TMP=$(mktemp -d /tmp/machineroom-panel-desktop-XXXXXX)
PIDS=()
cleanup() {
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]}"; do wait "$pid" 2>/dev/null || true; done
  rm -rf "$TMP"
}
trap cleanup EXIT
export XDG_CACHE_HOME="$TMP/cache" XDG_CONFIG_HOME="$TMP/config" \
  XDG_STATE_HOME="$TMP/state" XDG_DATA_HOME="$TMP/data"
mkdir -p "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$XDG_DATA_HOME"

FAILS=0
ok() { printf '  ok   %s\n' "$1"; }
ko() { printf '  FAIL %s\n' "$1" >&2; FAILS=$((FAILS + 1)); }
check() { # check <description> <command...>
  local what="$1"; shift
  if "$@"; then ok "$what"; else ko "$what"; fi
}
json_field() { # json_field <json> <python expression over d>
  python3 -c 'import json,sys; d=json.loads(sys.argv[1]); print(eval(sys.argv[2]))' "$1" "$2"
}

echo "== 1. CLI sin ventana ($PANEL)"
out=$("$PANEL" --help)
check "--help muestra el uso" grep -q "uso: machineroom-panel" <<<"$out"
out=$("$PANEL" status)
check "status sin cache dice «sin datos»" grep -q "sin datos" <<<"$out"
out=$("$PANEL" status --format waybar)
check "waybar sin cache: alt=unknown" test "$(json_field "$out" 'd["alt"]')" = unknown
rc=0; "$PANEL" status --format nope >/dev/null 2>&1 || rc=$?
check "formato desconocido sale con 2" test "$rc" = 2
"$PANEL" autostart enable >/dev/null
entry="$XDG_CONFIG_HOME/autostart/machineroom-panel.desktop"
check "autostart enable escribe la entrada XDG" test -f "$entry"
check "la entrada arranca en la bandeja (--hidden)" grep -q '^Exec=.* --hidden$' "$entry"
check "autostart status: activado" grep -q activado <<<"$("$PANEL" autostart status)"
"$PANEL" autostart disable >/dev/null
check "autostart disable borra la entrada" test ! -e "$entry"
check "disable dos veces no falla" grep -q "ya estaba" <<<"$("$PANEL" autostart disable)"

if [ "$CLI_ONLY" = 1 ]; then
  [ "$FAILS" = 0 ] || exit 1
  echo "panel-desktop: CLI pass (ventana no ejecutada: --cli-only)"
  exit 3
fi
if [ -z "${WAYLAND_DISPLAY:-}" ] && [ -z "${DISPLAY:-}" ]; then
  [ "$FAILS" = 0 ] || exit 1
  echo "not_run: sin WAYLAND_DISPLAY ni DISPLAY; solo se probó la CLI" >&2
  exit 3
fi
panel_running() { # by executable name, so this script's own argv never matches
  local exe
  for exe in /proc/[0-9]*/exe; do
    [ "$(basename "$(readlink "$exe" 2>/dev/null)")" = machineroom-panel ] && return 0
  done
  return 1
}
if panel_running; then
  [ "$FAILS" = 0 ] || exit 1
  echo "not_run: ya hay un machineroom-panel abierto en esta sesión (instancia única); ciérralo con «Salir» y repite" >&2
  exit 3
fi

echo "== 2. Ventana con runtime falso"
RT="$TMP/runtime"
mkdir -p "$RT/bin"
FIX="$ROOT/ui/src-tauri/tests/fixtures"
cp "$FIX/doctor-pass.json" "$RT/full-pass.json"
# The fixture warns about an unauthenticated runtime (amber): drop the warning
# so a healthy install reads green or blue.
python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); d["warnings"]=[]; json.dump(d, open(sys.argv[2],"w"))' \
  "$FIX/fast-pass.json" "$RT/fast.json"
python3 - "$FIX/doctor-pass.json" "$RT/full-fail.json" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
for check in report["checks"]:
    if check["id"] == "claude-code-skill-links":
        check.update(outcome="fail", severity="error", detail="1 skill package digest mismatch (prueba)")
report["outcome"] = "fail"
json.dump(report, open(sys.argv[2], "w"))
PY
echo pass >"$RT/mode"
cat >"$RT/bin/mr" <<EOF
#!/bin/sh
echo "\$*" >> "$RT/calls.log"
case " \$* " in
  *" --fast "*) cat "$RT/fast.json" ;;
  *" doctor "*) cat "$RT/full-\$(cat "$RT/mode").json" ;;
  *) echo '{}' ;;
esac
EOF
chmod 0755 "$RT/bin/mr"
export MACHINEROOM_RUNTIME="$RT"

launch() {
  "$PANEL" >>"$TMP/panel.log" 2>&1 &
  PIDS+=("$!")
}
wait_led() { # wait_led <regex> <seconds>: waits for a fresh (non-cached) check
  local deadline=$((SECONDS + $2)) alt=""
  while [ "$SECONDS" -lt "$deadline" ]; do
    if [ -s "$XDG_CACHE_HOME/machineroom/panel/snapshot.json" ]; then
      alt=$(json_field "$("$PANEL" status --format waybar)" 'd["alt"]')
      if [[ "$alt" =~ ^($1)$ ]]; then echo "$alt"; return 0; fi
    fi
    sleep 0.5
  done
  echo "${alt:-sin-cache}"
  return 1
}

launch
first=${PIDS[0]}
if alt=$(wait_led 'green|blue' 60); then ok "primera comprobación: piloto $alt"; else ko "piloto tras 60 s: $alt (log: $(tail -3 "$TMP/panel.log" 2>/dev/null))"; fi
check "ejecutó mr doctor --harness all --user" grep -q -- "doctor --harness all --user --source $RT --json" "$RT/calls.log"
check "ejecutó mr doctor --fast" grep -q -- "doctor --fast --runtime $RT --json" "$RT/calls.log"
snapshot=$("$PANEL" status --format json)
check "el estado tiene 4 pilotos" test "$(json_field "$snapshot" 'len(d["lamps"])')" = 4
check "versión leída del runtime" test "$(json_field "$snapshot" 'd["version"]')" = 12.2.0

if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] && command -v hyprctl >/dev/null 2>&1; then
  echo "== 3. Hyprland"
  found=""
  for _ in $(seq 1 20); do
    found=$(hyprctl clients -j | python3 -c '
import json, sys
for c in json.load(sys.stdin):
    if "machineroom" in (c.get("class","") + c.get("initialClass","")).lower():
        print(c.get("class",""), c.get("initialClass",""), c.get("title",""), sep="|"); break')
    [ -n "$found" ] && break
    sleep 0.5
  done
  check "hyprctl ve la ventana (class|initialClass|title = ${found:-ninguna})" test -n "$found"
  check "class de Wayland es machineroom-panel" test "${found%%|*}" = machineroom-panel
else
  echo "== 3. Hyprland: not_applicable (no hay sesión de Hyprland)"
fi

launch
second=${PIDS[1]}
for _ in $(seq 1 20); do kill -0 "$second" 2>/dev/null || break; sleep 0.25; done
check "segunda instancia termina y enfoca la primera" bash -c "! kill -0 $second 2>/dev/null"
check "la primera sigue viva" kill -0 "$first"

kill "$first" 2>/dev/null || true
wait "$first" 2>/dev/null || true
echo fail >"$RT/mode"
: >"$RT/calls.log"
launch
# The cache still says green until the new full check lands.
if alt=$(wait_led red 60); then ok "doctor con error obligatorio: piloto $alt"; else ko "esperaba rojo, quedó: $alt"; fi
tooltip=$(json_field "$("$PANEL" status --format waybar)" 'd["tooltip"]')
check "el tooltip de Waybar nombra Claude Code" grep -q "Claude Code" <<<"$tooltip"

if [ "$FAILS" != 0 ]; then
  echo "panel-desktop: $FAILS fallos (log del panel: $TMP/panel.log)" >&2
  cp "$TMP/panel.log" "${PANEL_DESKTOP_LOG:-/tmp/machineroom-panel-desktop.log}" 2>/dev/null || true
  exit 1
fi
echo "panel-desktop: pass"
