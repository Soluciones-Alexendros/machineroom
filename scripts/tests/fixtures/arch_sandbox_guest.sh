#!/usr/bin/env bash
# Executed only in the Arch VM after cloud-init mounts the seed volume.
set -Eeuo pipefail

seed=/run/mr-test-seed
# Assigned here so shellcheck sees a top-level binding; init may refresh it.
results=${MR_ARCH_SANDBOX_RESULTS:-/run/mr-results}
# shellcheck source=arch_sandbox_stages.sh
source "$seed/arch_sandbox_stages.sh"
arch_sandbox_stages_init

if [[ -f $seed/fail-at ]]; then
    MR_ARCH_SANDBOX_FAIL_AT=$(tr -d '[:space:]' <"$seed/fail-at")
    export MR_ARCH_SANDBOX_FAIL_AT
fi

write_diagnosis() {
    {
        printf 'last_step=%s\n' "$LAST_STEP"
        printf 'uname=%s\n' "$(uname -a 2>/dev/null || true)"
        printf 'cloud_init_schema:\n'
        grep -E 'schema|failed schema|Invalid cloud-config' /var/log/cloud-init.log 2>/dev/null || true
        printf '\ngpg_status:\n'
        if [[ -f ${trust:-/nonexistent}/status ]]; then
            cat "$trust/status"
        else
            printf '(missing)\n'
        fi
        printf '\nstages:\n'
        if [[ -f $results/stages.log ]]; then
            cat "$results/stages.log"
        else
            printf '(missing)\n'
        fi
        printf '\njournal_cloud_init:\n'
        journalctl --no-pager -u cloud-init-local.service -u cloud-init-main.service \
            -u cloud-init-network.service -u cloud-config.service -u cloud-final.service -n 200 2>/dev/null || true
    } >"$results/diagnosis.txt"
    sync
}

on_err() {
    local line=$1 code=$2
    arch_sandbox_close_stage "$code"
    printf 'MACHINEROOM_ARCH_SANDBOX_FAIL line=%s exit=%s step=%s\n' \
        "$line" "$code" "$LAST_STEP" | tee "$results/fail.log" >/dev/kmsg
    printf 'MACHINEROOM_ARCH_SANDBOX_FAIL line=%s exit=%s step=%s\n' \
        "$line" "$code" "$LAST_STEP" >&2
    write_diagnosis
}
trap 'on_err "$LINENO" "$?"' ERR

step() {
    local code=0
    arch_sandbox_step "$1" || code=$?
    if [[ $code -ne 0 ]]; then
        write_diagnosis
        exit "$code"
    fi
}

package="$seed/bubblewrap.pkg.tar.zst"
keyring=/usr/share/pacman/keyrings
trust=$(mktemp -d /run/mr-pacman-trust.XXXXXX)
export GNUPGHOME=$trust
# Offline guest: do not start dirmngr or talk to keyservers.
gpg_options=(--homedir "$trust" --batch --no-autostart --no-auto-key-retrieve)

step import-arch-keys
# The signed cloud image supplies the Arch public keys and trust anchors.
# Verification in the offline guest requires no generated local signing key.
gpg "${gpg_options[@]}" --import-options import-export \
    --import "$keyring/archlinux.gpg" >"$trust/pubring.gpg"
awk -F: 'length($1) == 40 && $1 ~ /^[[:xdigit:]]+$/ {print $1 ":6:"}' \
    "$keyring/archlinux-trusted" | gpg "${gpg_options[@]}" --import-ownertrust

step verify-bubblewrap
gpg "${gpg_options[@]}" --keyring "$trust/pubring.gpg" \
    --status-fd 1 --verify "$package.sig" "$package" | tee "$trust/status"
awk '
    FILENAME == ARGV[1] { revoked[toupper($1)] = 1; next }
    $1 == "[GNUPG:]" && $2 == "GOODSIG" { good++ }
    $1 == "[GNUPG:]" && $2 == "VALIDSIG" {
        valid++
        if (toupper($3) in revoked || toupper($NF) in revoked) bad = 1
    }
    $1 == "[GNUPG:]" && $2 ~ /^TRUST_(FULLY|ULTIMATE)$/ { trusted++ }
    $1 == "[GNUPG:]" && $2 ~ /^(BADSIG|ERRSIG|EXPSIG|EXPKEYSIG|REVKEYSIG)$/ { bad = 1 }
    END { exit !(good == 1 && valid == 1 && trusted == 1 && !bad) }
' "$keyring/archlinux-revoked" "$trust/status"

step install-bwrap
package_info=$(bsdtar -xOf "$package" .PKGINFO)
grep -Fxq 'pkgname = bubblewrap' <<<"$package_info"
grep '^pkgver = ' <<<"$package_info"
bsdtar -xOf "$package" usr/bin/bwrap >"$trust/bwrap"
test -s "$trust/bwrap"
install -m 755 "$trust/bwrap" /usr/bin/bwrap
install -m 755 "$seed/mr" "$seed/mr-mcp" /usr/local/bin/

step guest-identity
[[ $(< /usr/lib/os-release) == *$'\nID=arch\n'* ]]
kernel=$(uname -r)
[[ $kernel =~ ^[0-9]+\.[0-9]+\.[0-9]+-arch[0-9]+-[0-9]+$ ]]
arch_sandbox_emit "Guest kernel: $kernel"
pacman -Q linux systemd

step user-session
uid=$(id -u mr-check)
runtime=/run/user/$uid
loginctl enable-linger mr-check
systemctl start "user@$uid.service"
as_guest() {
    runuser -u mr-check -- env XDG_RUNTIME_DIR="$runtime" DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus" "$@"
}

for project in cli mcp artifacts linked outside denied denied-mcp denied-artifacts denied-mcp-artifacts; do
    install -d -o mr-check -g mr-check "/home/mr-check/$project"
done

step doctor-pass
doctor=$(as_guest /usr/local/bin/mr doctor --sandbox --json)
printf '%s\n' "$doctor"
python -c '
import json, sys
report = json.load(sys.stdin)
assert report["outcome"] == "pass", report
assert report["checks"]["landlock"]["abi"] >= 3, report
for name in ("landlock", "namespaces", "cgroup"):
    assert report["checks"][name]["outcome"] == "pass", report
' <<<"$doctor"

step init-cli
as_guest /usr/local/bin/mr run init --repo /home/mr-check/cli
test -f /home/mr-check/cli/.machineroom/project.yaml
test -d /home/mr-check/cli/.machineroom/schemas

mcp_init() {
    local project=$1 expected=$2 response
    response=$(as_guest /usr/local/bin/mr-mcp --repo "/home/mr-check/$project" --allow-init <<'EOF'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_registered","arguments":{"operation":"init"}}}
EOF
    )
    printf '%s\n' "$response"
    python -c '
import json, sys
responses = [json.loads(line) for line in sys.stdin]
result = next(line["result"] for line in responses if line["id"] == 2)
assert result["structuredContent"]["outcome"] == sys.argv[1], result
assert result["isError"] == (sys.argv[1] == "blocked"), result
' "$expected" <<<"$response"
}

step init-mcp
mcp_init mcp succeeded
test -f /home/mr-check/mcp/.machineroom/project.yaml

artifact() {
    local operation=$1 name=$2 content=$3 project=$4
    python -c 'import json,sys; print(json.dumps({"name":sys.argv[1],"content":sys.argv[2]}))' "$name" "$content" \
        | as_guest /usr/local/bin/mr run "$operation" --repo "/home/mr-check/$project" --params -
}

step artifacts
artifact schema_write request.json '{}' artifacts
artifact status_board local.md '# Status board' artifacts
artifact specify brief.md '# Specification' artifacts
artifact plan next.md '# Plan' artifacts
artifact tasks next.md '# Tasks' artifacts
artifact plan_self_change self.md '# Self change' artifacts
for file in schemas/request.json status-boards/local.md specifications/brief.md plans/next.md tasks/next.md plans/self.md; do
    test -s "/home/mr-check/artifacts/.machineroom/$file"
done
code=0
artifact schema_write request.json '{"changed":true}' artifacts || code=$?
[[ $code == 3 && $(</home/mr-check/artifacts/.machineroom/schemas/request.json) == '{}' ]]

step deny-symlink
as_guest mkdir /home/mr-check/linked/.machineroom
as_guest ln -s /home/mr-check/outside /home/mr-check/linked/.machineroom/specifications
code=0
artifact specify linked.md '# Linked destination' linked || code=$?
[[ $code == 3 ]]
test ! -e /home/mr-check/outside/linked.md

mcp_artifact() {
    local project=$1 expected=$2 response
    response=$(as_guest /usr/local/bin/mr-mcp --repo "/home/mr-check/$project" --allow-workspace <<'EOF'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_registered","arguments":{"operation":"specify","params":{"name":"mcp.md","content":"# MCP specification"}}}}
EOF
    )
    printf '%s\n' "$response"
    python -c '
import json, sys
result = [json.loads(line) for line in sys.stdin][-1]["result"]
assert result["structuredContent"]["outcome"] == sys.argv[1], result
assert result["isError"] == (sys.argv[1] == "blocked"), result
' "$expected" <<<"$response"
}

step artifact-mcp
mcp_artifact mcp succeeded
test -s /home/mr-check/mcp/.machineroom/specifications/mcp.md

step deny-namespaces
namespace_limit=$(sysctl -n user.max_user_namespaces)
trap 'sysctl -w "user.max_user_namespaces=$namespace_limit" >/dev/null' EXIT
sysctl -w user.max_user_namespaces=0
code=0
doctor=$(as_guest /usr/local/bin/mr doctor --sandbox --json) || code=$?
printf '%s\n' "$doctor"
[[ $code == 3 ]]
python -c '
import json, sys
report = json.load(sys.stdin)
assert report["outcome"] == "blocked", report
assert report["checks"]["namespaces"]["outcome"] == "blocked", report
assert report["checks"]["landlock"]["outcome"] == "pass", report
assert report["checks"]["cgroup"]["outcome"] == "pass", report
' <<<"$doctor"
code=0
as_guest /usr/local/bin/mr run init --repo /home/mr-check/denied || code=$?
[[ $code == 3 ]]
test ! -e /home/mr-check/denied/.machineroom
mcp_init denied-mcp blocked
test ! -e /home/mr-check/denied-mcp/.machineroom
code=0
artifact schema_write blocked.json '{}' denied-artifacts || code=$?
[[ $code == 3 ]]
test ! -e /home/mr-check/denied-artifacts/.machineroom
mcp_artifact denied-mcp-artifacts blocked
test ! -e /home/mr-check/denied-mcp-artifacts/.machineroom
sysctl -w "user.max_user_namespaces=$namespace_limit"
trap - EXIT
trap 'on_err "$LINENO" "$?"' ERR

step pass
arch_sandbox_close_stage 0
printf 'MACHINEROOM_ARCH_SANDBOX_PASS\n' | tee -a "$results/steps.log" >/dev/kmsg
printf 'MACHINEROOM_ARCH_SANDBOX_PASS\n'
write_diagnosis
