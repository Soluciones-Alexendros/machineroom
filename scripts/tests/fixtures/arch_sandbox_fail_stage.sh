#!/usr/bin/env bash
# Host-side fixture: exercise stage begin/end/exit and an induced failure.
# Writes the same results-disk markers the guest uses; no QEMU required.
set -euo pipefail

results=${MR_ARCH_SANDBOX_RESULTS:?MR_ARCH_SANDBOX_RESULTS is required}
fail_at=${MR_ARCH_SANDBOX_FAIL_AT:?MR_ARCH_SANDBOX_FAIL_AT is required}
stages_lib=${MR_ARCH_SANDBOX_STAGES_LIB:?MR_ARCH_SANDBOX_STAGES_LIB is required}

# shellcheck source=arch_sandbox_stages.sh
source "$stages_lib"
arch_sandbox_stages_init
export MR_ARCH_SANDBOX_FAIL_AT=$fail_at
export MR_ARCH_SANDBOX_FAIL_EXIT=${MR_ARCH_SANDBOX_FAIL_EXIT:-42}

step() {
    local code=0
    arch_sandbox_step "$1" || code=$?
    if [[ $code -ne 0 ]]; then
        exit "$code"
    fi
}

step import-arch-keys
arch_sandbox_emit "fixture: imported keys"
step verify-bubblewrap
arch_sandbox_emit "fixture: verified package"
step install-bwrap
arch_sandbox_emit "fixture: installed bwrap"
step doctor-pass
arch_sandbox_emit "fixture: doctor passed"
step pass
arch_sandbox_close_stage 0
printf 'MACHINEROOM_ARCH_SANDBOX_PASS\n' | tee -a "$results/steps.log"
