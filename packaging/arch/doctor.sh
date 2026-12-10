#!/usr/bin/env bash
# Package post-install probe. Diagnostics are owned by the native `mr doctor`
# (runtime/src/doctor.rs); this script only sequences the packaged release check
# and the two native doctor passes. No shell diagnostics are implemented here.
set -euo pipefail
# Force the Rust core so every step runs the native implementation.
export MR_CORE=rs

package_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../share/machineroom" && pwd -P)
user_runtime="${HOME:?HOME is required}/.machineroom"
"$package_dir/bin/mr" validate --release "$package_dir" --json
if [[ -x "$user_runtime/bin/mr" ]]; then
  "$package_dir/bin/mr" doctor --fast --runtime "$user_runtime" --json
fi
"$package_dir/bin/mr" doctor --sandbox --json
