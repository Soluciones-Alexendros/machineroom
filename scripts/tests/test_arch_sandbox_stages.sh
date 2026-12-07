#!/usr/bin/env bash
# Focused Fase 1B check: induced guest failure names stage + exit on the
# results volume even after an unmount (simulated VM poweroff).
set -euo pipefail

root=$(cd "$(dirname "$(realpath -- "$0")")/../.." && pwd)
fixtures=$root/scripts/tests/fixtures
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

results_live=$scratch/results-live
mkdir -p -- "$results_live"
export MR_ARCH_SANDBOX_RESULTS=$results_live
export MR_ARCH_SANDBOX_FAIL_AT=doctor-pass
export MR_ARCH_SANDBOX_FAIL_EXIT=42
export MR_ARCH_SANDBOX_STAGES_LIB=$fixtures/arch_sandbox_stages.sh

set +e
bash "$fixtures/arch_sandbox_fail_stage.sh"
status=$?
set -e

[[ $status == 42 ]] || {
    printf 'expected induced exit 42, got %s\n' "$status" >&2
    exit 1
}

for required in last-step stages.log fail.log steps.log; do
    [[ -f $results_live/$required ]] || {
        printf 'missing live results marker: %s\n' "$required" >&2
        exit 1
    }
done

grep -Fxq 'doctor-pass' "$results_live/last-step"
grep -Eq 'MACHINEROOM_ARCH_SANDBOX_FAIL .* exit=42 step=doctor-pass' "$results_live/fail.log"
grep -Eq '^STAGE begin name=doctor-pass$' "$results_live/steps.log"
grep -Eq '^STAGE end name=doctor-pass exit=42$' "$results_live/steps.log"
grep -Eq '^name=doctor-pass exit=42$' "$results_live/stages.log"
grep -Eq '^name=verify-bubblewrap exit=0$' "$results_live/stages.log"
! grep -q 'MACHINEROOM_ARCH_SANDBOX_PASS' "$results_live/steps.log"

# Persist onto an ext4 image and harvest after unmount (poweroff analogue).
if ! command -v mkfs.ext4 >/dev/null || ! command -v debugfs >/dev/null; then
    printf 'not_run: mkfs.ext4/debugfs unavailable for results-disk harvest check\n' >&2
    printf 'MACHINEROOM_ARCH_SANDBOX_STAGES_PASS live-only\n'
    exit 0
fi

img=$scratch/results.img
truncate -s 8M "$img"
mkfs.ext4 -F -q -L mr-results "$img"
mount_dir=$scratch/mnt
mkdir -p -- "$mount_dir"
if ! mount -o loop "$img" "$mount_dir" 2>/dev/null; then
    # Non-root hosts cannot mount; fall back to debugfs write via e2tools-less path:
    # copy markers into a fresh live dir and use debugfs write if available.
    if command -v debugfs >/dev/null; then
        for name in last-step stages.log fail.log steps.log; do
            debugfs -w -R "write $results_live/$name /$name" "$img" >/dev/null 2>&1 || {
                printf 'not_run: cannot populate ext4 results image without mount/write\n' >&2
                printf 'MACHINEROOM_ARCH_SANDBOX_STAGES_PASS live-only\n'
                exit 0
            }
        done
    else
        printf 'not_run: cannot mount results image without privileges\n' >&2
        printf 'MACHINEROOM_ARCH_SANDBOX_STAGES_PASS live-only\n'
        exit 0
    fi
else
    cp -a -- "$results_live"/. "$mount_dir"/
    sync
    umount "$mount_dir"
fi

harvest=$scratch/harvest
mkdir -p -- "$harvest"
extract_one() {
    local name=$1
    local tmp=$harvest/$name
    rm -f -- "$tmp"
    if debugfs -R "stat /$name" "$img" >/dev/null 2>&1; then
        debugfs -R "dump -p /$name $tmp" "$img" >/dev/null 2>&1 || true
    fi
}
for name in last-step stages.log fail.log steps.log; do
    extract_one "$name"
    [[ -f $harvest/$name ]] || {
        printf 'harvest missing %s after simulated poweroff\n' "$name" >&2
        exit 1
    }
done

grep -Fxq 'doctor-pass' "$harvest/last-step"
grep -Eq 'MACHINEROOM_ARCH_SANDBOX_FAIL .* exit=42 step=doctor-pass' "$harvest/fail.log"
grep -Eq '^name=doctor-pass exit=42$' "$harvest/stages.log"

printf 'MACHINEROOM_ARCH_SANDBOX_STAGES_PASS\n'
