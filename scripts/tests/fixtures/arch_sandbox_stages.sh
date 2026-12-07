#!/usr/bin/env bash
# Stage begin/end/exit helpers for the Arch sandbox guest (and host fixtures).
# Sourced by arch_sandbox_guest.sh; not executed directly in the VM.

arch_sandbox_stages_init() {
    results=${MR_ARCH_SANDBOX_RESULTS:-/run/mr-results}
    mkdir -p -- "$results"
    LAST_STEP=${LAST_STEP:-start}
    STAGE_OPEN=
    : >"$results/stages.log"
    : >"$results/steps.log"
}

arch_sandbox_emit() {
    printf '%s\n' "$*" | tee -a "$results/steps.log" >/dev/null
    if [[ -w /dev/kmsg ]]; then
        printf '%s\n' "$*" >/dev/kmsg || true
    fi
    printf '%s\n' "$*"
}

arch_sandbox_close_stage() {
    local status=${1:-0}
    [[ -n ${STAGE_OPEN:-} ]] || return 0
    arch_sandbox_emit "STAGE end name=$STAGE_OPEN exit=$status"
    printf 'name=%s exit=%s\n' "$STAGE_OPEN" "$status" >>"$results/stages.log"
    sync
    STAGE_OPEN=
}

arch_sandbox_step() {
    local name=$1
    arch_sandbox_close_stage 0
    LAST_STEP=$name
    STAGE_OPEN=$name
    printf '%s\n' "$LAST_STEP" >"$results/last-step"
    arch_sandbox_emit "STAGE begin name=$LAST_STEP"
    sync
    if [[ -n ${MR_ARCH_SANDBOX_FAIL_AT:-} && $MR_ARCH_SANDBOX_FAIL_AT == "$LAST_STEP" ]]; then
        local code=${MR_ARCH_SANDBOX_FAIL_EXIT:-42}
        {
            printf 'MACHINEROOM_ARCH_SANDBOX_FAIL line=induced exit=%s step=%s\n' \
                "$code" "$LAST_STEP"
        } | tee "$results/fail.log" >/dev/null
        if [[ -w /dev/kmsg ]]; then
            printf 'MACHINEROOM_ARCH_SANDBOX_FAIL line=induced exit=%s step=%s\n' \
                "$code" "$LAST_STEP" >/dev/kmsg || true
        fi
        printf 'MACHINEROOM_ARCH_SANDBOX_FAIL line=induced exit=%s step=%s\n' \
            "$code" "$LAST_STEP" >&2
        arch_sandbox_close_stage "$code"
        return "$code"
    fi
    return 0
}
