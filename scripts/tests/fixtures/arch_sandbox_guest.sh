#!/usr/bin/env bash
# Executed only in the Arch VM after cloud-init mounts the seed volume.
set -euo pipefail

seed=/run/mr-test-seed
pacman-key --init
pacman-key --populate archlinux
pacman-key --verify "$seed/bubblewrap.pkg.tar.zst.sig" "$seed/bubblewrap.pkg.tar.zst"
pacman -U --noconfirm "$seed/bubblewrap.pkg.tar.zst"
install -m 755 "$seed/mr" "$seed/mr-mcp" /usr/local/bin/

[[ $(< /usr/lib/os-release) == *$'\nID=arch\n'* ]]
kernel=$(uname -r)
[[ $kernel =~ ^[0-9]+\.[0-9]+\.[0-9]+-arch[0-9]+-[0-9]+$ ]]
printf 'Guest kernel: %s\n' "$kernel"
pacman -Q linux bubblewrap systemd

uid=$(id -u mr-check)
runtime=/run/user/$uid
loginctl enable-linger mr-check
systemctl start "user@$uid.service"
as_guest() {
    runuser -u mr-check -- env XDG_RUNTIME_DIR="$runtime" DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus" "$@"
}

for project in cli mcp denied denied-mcp; do
    install -d -o mr-check -g mr-check "/home/mr-check/$project"
done

doctor=$(as_guest /usr/local/bin/mr doctor --sandbox --json)
printf '%s\n' "$doctor"
python -c '
import json, sys
report = json.load(sys.stdin)
assert report["outcome"] == "pass", report
assert report["checks"]["landlock"]["abi"] >= 3, report
for name in ("landlock", "namespaces", "cgroup"):
    assert report["checks"][name]["outcome"] == "pass", report
' <<< "$doctor"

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
' "$expected" <<< "$response"
}
mcp_init mcp succeeded
test -f /home/mr-check/mcp/.machineroom/project.yaml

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
' <<< "$doctor"
code=0
as_guest /usr/local/bin/mr run init --repo /home/mr-check/denied || code=$?
[[ $code == 3 ]]
test ! -e /home/mr-check/denied/.machineroom
mcp_init denied-mcp blocked
test ! -e /home/mr-check/denied-mcp/.machineroom
sysctl -w "user.max_user_namespaces=$namespace_limit"
trap - EXIT

printf 'MACHINEROOM_ARCH_SANDBOX_PASS\n'
