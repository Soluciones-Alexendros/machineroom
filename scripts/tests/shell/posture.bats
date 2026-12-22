#!/usr/bin/env bats
# skills/local-security/scripts/postura_seguridad.sh against a fake host.
load helpers

setup() {
  SCRIPT="$ROOT/skills/local-security/scripts/postura_seguridad.sh"
  export MR_SECURITYFS="$BATS_TEST_TMPDIR/securityfs"
  mkdir -p "$MR_SECURITYFS"
  link_tools bash cat mktemp rm basename id grep wc sed uname head awk python3 ls tr dirname
  unset CANON_TERMINAL_DIR CANON_AUDIT_KEY MR_ALLOW_SUDO
}

# units NAME=STATE...: systemctl show answers as systemd does for loaded and missing units.
units() {
  local body='unit="${!#}"; [[ "$*" == *show* ]] || exit 0; case "$unit" in' pair
  for pair in "$@"; do
    body+=" ${pair%%=*}) printf 'LoadState=loaded\nActiveState=${pair#*=}\n' ;;"
  done
  stub systemctl "$body *) printf 'LoadState=not-found\nActiveState=inactive\n' ;; esac"
}

@test "help and invalid arguments" {
  run -0 isolated bash "$SCRIPT" --help
  has "Uso:"
  run -2 isolated bash "$SCRIPT" --nope
  has "argumento inválido: --nope"
}

@test "a missing required tool is a controlled error" {
  rm "$BATS_TEST_TMPDIR/bin/cat"
  run -1 isolated bash "$SCRIPT"
  has "falta dependencia requerida: cat"
}

@test "sshd is found under its Arch name" {
  units sshd=active
  run -0 isolated bash "$SCRIPT"
  has "sshd: active"
}

@test "sshd is found under its Debian name and missing is not inactive" {
  units ssh=active
  run -0 isolated bash "$SCRIPT"
  has "sshd: active"
  units
  run -0 isolated bash "$SCRIPT"
  has "sshd: no-instalado"
}

@test "a stopped or failed unit is reported as such, a missing one as unknown" {
  units auditd=inactive clamav-daemon=failed
  run -0 isolated bash "$SCRIPT"
  has "auditd: inactive"
  has "clamav_daemon: failed"
  has "apparmor_service: ?"
  has "freshclam: no-instalado"
}

@test "without systemd nothing is claimed" {
  run -0 isolated bash "$SCRIPT"
  has "auditd: ?"
  has "sshd: ?"
  has "failed_units: ?"
  has "ufw: no-instalado"
}

@test "lockdown reports only the active mode" {
  echo 'none [integrity] confidentiality' > "$MR_SECURITYFS/lockdown"
  run -0 isolated bash "$SCRIPT"
  has "lockdown: integrity"
  lacks "confidentiality"
}

@test "landlock is read from the active LSM list" {
  echo 'capability,landlock,lockdown,yama' > "$MR_SECURITYFS/lsm"
  run -0 isolated bash "$SCRIPT"
  has "landlock: activo"
  echo 'capability,nolandlock' > "$MR_SECURITYFS/lsm"
  run -0 isolated bash "$SCRIPT"
  lacks "landlock: activo"
}

@test "'No rules' counts as zero audit rules" {
  stub id 'echo 0'
  stub sudo 'shift; "$@"'
  stub auditctl '[[ "$1" == -l ]] && echo "No rules" || echo "enabled 1"'
  MR_ALLOW_SUDO=1 run -0 isolated bash "$SCRIPT"
  has "audit_reglas: 0 "
  has "audit_inmutable: 1"
}

@test "the canon audit key is matched literally" {
  stub sudo 'shift; "$@"'
  stub auditctl '[[ "$1" == -l ]] && printf -- "-w /a -k a.b\n-w /b -k aXb\n"'
  MR_ALLOW_SUDO=1 CANON_AUDIT_KEY=a.b run -0 isolated bash "$SCRIPT"
  has "audit_reglas: 2 "
  has "terminal_canon_audit: 1 "
}

@test "sudo is never called without the opt-in" {
  [ "$(id -u)" -ne 0 ] || skip "root reads without sudo"
  stub sudo 'exit 1'
  stub auditctl 'exit 1'
  stub ufw 'exit 1'
  run -0 isolated bash "$SCRIPT"
  not_called '^sudo'
  has "ufw: sin sudo"
}

@test "JSON keeps every aa-status line" {
  stub aa-status 'printf "12 profiles are loaded.\n10 profiles are in enforce mode.\n"'
  run -0 isolated bash "$SCRIPT" --json
  python3 -c '
import json, sys
data = json.loads(sys.argv[1])
assert data["aa_status"] == "12 profiles are loaded.; 10 profiles are in enforce mode.", data
' "$output"
}

@test "canon directory: not configured, missing and present" {
  run -0 isolated bash "$SCRIPT"
  has "canon_terminal: no-configurado"
  CANON_TERMINAL_DIR="$BATS_TEST_TMPDIR/none" run -0 isolated bash "$SCRIPT"
  has "canon_terminal: ausente"
  CANON_TERMINAL_DIR="$BATS_TEST_TMPDIR" run -0 isolated bash "$SCRIPT"
  has "canon_terminal: d"
}
