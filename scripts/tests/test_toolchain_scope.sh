#!/usr/bin/env bash
# Run registered toolchain acceptance from a disposable repository using the installed CLI entry.
set -euo pipefail

if [[ $# != 1 ]]; then
    printf 'Usage: %s PATH_TO_MR\n' "$0" >&2
    exit 2
fi
binary=$(realpath -e -- "$1")
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
mkdir -- "$fixture/bin" "$fixture/project"
install -m 755 -- "$binary" "$fixture/bin/mr"
install -m 755 -- "$(dirname "$binary")/mr-mcp" "$fixture/bin/mr-mcp"
mr=$fixture/bin/mr
cd "$fixture/project"
git init -q

cat > Makefile <<'MAKE'
.PHONY: validate test-red test-green sbom package
validate:
	test ! -e .git
	test ! -e .env
	test -z "$$MR_TOOLCHAIN_SENTINEL"
	python3 -c 'import errno, socket; exec("try:\n  socket.socket()\nexcept OSError as error:\n  assert error.errno == errno.EPERM, error\nelse:\n  raise AssertionError(\"network socket opened\")")'
	printf 'discarded\n' > isolated.txt
test-red:
	mkdir -p dist
	printf '%s\n' '{"cases":1,"failures":1,"errors":0}' > dist/test-red.json
	exit 1
test-green:
	printf '%s\n' '{"cases":1,"failures":0,"errors":0}' > dist/test-green.json
sbom:
	mkdir -p dist
	printf '%s\n' '{"bomFormat":"CycloneDX","specVersion":"1.6","components":[{"name":"fixture","type":"application"}]}' > dist/sbom.cdx.json
package:
	mkdir -p dist
	tar --mtime=@0 -czf dist/package.tar.gz Makefile
MAKE
printf 'synthetic secret\n' > .env
git add -f Makefile .env
export MR_TOOLCHAIN_SENTINEL=synthetic

for operation in local_gates red_green sbom_generate package; do
    "$mr" run "$operation" --repo "$PWD" | tee "$fixture/$operation.json"
done
test ! -e dist
test ! -e isolated.txt
response=$("$fixture/bin/mr-mcp" --repo "$PWD" --allow-toolchain <<'EOF'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_registered","arguments":{"operation":"local_gates"}}}
EOF
)
python3 -c '
import json, sys
result = [json.loads(line) for line in sys.stdin][-1]["result"]
assert result["isError"] is False, result
assert result["structuredContent"]["outcome"] == "succeeded", result
' <<< "$response"
test ! -e isolated.txt
python3 - "$fixture" <<'PY'
import hashlib
import json
import sys
from pathlib import Path

fixture = Path(sys.argv[1])
for operation in ("sbom_generate", "package"):
    result = json.loads((fixture / f"{operation}.json").read_text())
    artifact = Path(result["artifact"])
    body = artifact.read_bytes()
    assert result["bytes"] == len(body)
    assert result["sha256"] == hashlib.sha256(body).hexdigest()
    assert result["sha256"] in artifact.name
PY

"$mr" run package --repo "$PWD"
test "$(find .machineroom/build/package -type f | wc -l)" -eq 1
sed -i 's/"failures":1/"failures":0/' Makefile
code=0
"$mr" run red_green --repo "$PWD" || code=$?
[[ $code == 3 ]]
printf 'Installed toolchain scope checks passed\n'
