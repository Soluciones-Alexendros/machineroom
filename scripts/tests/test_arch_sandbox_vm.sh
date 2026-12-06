#!/usr/bin/env bash
# Boot Arch's signed stock kernel in a disposable, offline VM.
set -euo pipefail

if [[ $# -lt 3 || $# -gt 4 ]]; then
    printf 'Usage: %s MR MR_MCP EVIDENCE_DIR [pinned|latest]\n' "$0" >&2
    exit 2
fi
for tool in bsdtar gpg gpgv qemu-img qemu-system-x86_64; do
    command -v "$tool" >/dev/null || {
        printf 'Missing Arch VM prerequisite: %s\n' "$tool" >&2
        exit 3
    }
done
if ! command -v debugfs >/dev/null; then
    printf 'Missing Arch VM prerequisite: debugfs (e2fsprogs)\n' >&2
    exit 3
fi
if ! command -v python3 >/dev/null; then
    printf 'Missing Arch VM prerequisite: python3\n' >&2
    exit 3
fi

mr=$(realpath -e -- "$1")
mcp=$(realpath -e -- "$2")
mkdir -p -- "$3"
evidence=$(realpath -e -- "$3")
mode=${4:-${MR_ARCH_SANDBOX_MODE:-pinned}}
case "$mode" in
    pinned|latest) ;;
    *)
        printf 'Invalid sandbox mode: %s (expected pinned|latest)\n' "$mode" >&2
        exit 2
        ;;
esac
fixtures=$(dirname "$(realpath -- "$0")")/fixtures
pins_file=$fixtures/arch-sandbox-pins.json
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

curl_options=(--fail --silent --show-error --location --proto '=https' --proto-redir '=https' --retry 2)

verify_sha256() {
    local path=$1 expected=$2
    local actual
    actual=$(sha256sum -- "$path" | awk '{print $1}')
    if [[ $actual != "$expected" ]]; then
        printf 'SHA-256 mismatch for %s: got %s want %s\n' "$path" "$actual" "$expected" >&2
        exit 4
    fi
}

write_pin_record() {
    local image_url=$1 image_sha=$2 bubblewrap_url=$3 bubblewrap_sha=$4 bubblewrap_pkgver=$5
    python3 - "$evidence/pins-used.json" "$mode" "$image_url" "$image_sha" \
        "$bubblewrap_url" "$bubblewrap_sha" "$bubblewrap_pkgver" <<'PY'
import json, sys
path, mode, image_url, image_sha, bubblewrap_url, bubblewrap_sha, bubblewrap_pkgver = sys.argv[1:]
path_obj = __import__("pathlib").Path(path)
path_obj.write_text(
    json.dumps(
        {
            "mode": mode,
            "image_url": image_url,
            "image_sha256": image_sha,
            "bubblewrap_url": bubblewrap_url,
            "bubblewrap_sha256": bubblewrap_sha,
            "bubblewrap_pkgver": bubblewrap_pkgver,
        },
        indent=2,
        sort_keys=True,
    )
    + "\n",
    encoding="utf-8",
)
PY
}

if [[ -n ${MR_ARCH_VM_CACHE:-} ]]; then
    downloads=$(realpath -e -- "$MR_ARCH_VM_CACHE")
    if [[ $mode == pinned ]]; then
        read -r image_url image_sha bubblewrap_url bubblewrap_sha bubblewrap_pkgver < <(
            python3 - "$pins_file" <<'PY'
import json, sys
pins = json.loads(open(sys.argv[1], encoding="utf-8").read())
print(
    pins["image_url"],
    pins["image_sha256"],
    pins["bubblewrap_url"],
    pins["bubblewrap_sha256"],
    pins["bubblewrap_pkgver"],
)
PY
        )
        verify_sha256 "$downloads/arch.qcow2" "$image_sha"
        verify_sha256 "$downloads/bubblewrap.pkg.tar.zst" "$bubblewrap_sha"
        write_pin_record "$image_url" "$image_sha" "$bubblewrap_url" "$bubblewrap_sha" "$bubblewrap_pkgver"
    else
        write_pin_record \
            "cache://${MR_ARCH_VM_CACHE}/arch.qcow2" "$(sha256sum "$downloads/arch.qcow2" | awk '{print $1}')" \
            "cache://${MR_ARCH_VM_CACHE}/bubblewrap.pkg.tar.zst" \
            "$(sha256sum "$downloads/bubblewrap.pkg.tar.zst" | awk '{print $1}')" \
            "from-cache"
    fi
else
    downloads=$scratch
    if [[ $mode == pinned ]]; then
        read -r image_url image_sha bubblewrap_url bubblewrap_sha bubblewrap_pkgver < <(
            python3 - "$pins_file" <<'PY'
import json, sys
pins = json.loads(open(sys.argv[1], encoding="utf-8").read())
print(
    pins["image_url"],
    pins["image_sha256"],
    pins["bubblewrap_url"],
    pins["bubblewrap_sha256"],
    pins["bubblewrap_pkgver"],
)
PY
        )
        curl "${curl_options[@]}" --retry-max-time 480 --max-time 480 "$image_url" -o "$downloads/arch.qcow2"
        curl "${curl_options[@]}" --max-time 60 "$image_url.sig" -o "$downloads/arch.qcow2.sig"
        curl "${curl_options[@]}" --max-time 60 "$bubblewrap_url" -o "$downloads/bubblewrap.pkg.tar.zst"
        curl "${curl_options[@]}" --max-time 60 "$bubblewrap_url.sig" -o "$downloads/bubblewrap.pkg.tar.zst.sig"
        verify_sha256 "$downloads/arch.qcow2" "$image_sha"
        verify_sha256 "$downloads/bubblewrap.pkg.tar.zst" "$bubblewrap_sha"
        write_pin_record "$image_url" "$image_sha" "$bubblewrap_url" "$bubblewrap_sha" "$bubblewrap_pkgver"
    else
        image_url=https://fastly.mirror.pkgbuild.com/images/latest/Arch-Linux-x86_64-cloudimg.qcow2
        bubblewrap_url=https://archlinux.org/packages/extra/x86_64/bubblewrap/download/
        curl "${curl_options[@]}" --retry-max-time 480 --max-time 480 "$image_url" -o "$downloads/arch.qcow2"
        curl "${curl_options[@]}" --max-time 60 "$image_url.sig" -o "$downloads/arch.qcow2.sig"
        resolved_bubblewrap=$(curl "${curl_options[@]}" --max-time 60 --write-out '%{url_effective}' \
            "$bubblewrap_url" -o "$downloads/bubblewrap.pkg.tar.zst")
        curl "${curl_options[@]}" --max-time 60 "$resolved_bubblewrap.sig" -o "$downloads/bubblewrap.pkg.tar.zst.sig"
        image_sha=$(sha256sum "$downloads/arch.qcow2" | awk '{print $1}')
        bubblewrap_sha=$(sha256sum "$downloads/bubblewrap.pkg.tar.zst" | awk '{print $1}')
        bubblewrap_pkgver=$(bsdtar -xOf "$downloads/bubblewrap.pkg.tar.zst" .PKGINFO \
            | awk -F ' = ' '$1 == "pkgver" {ver=$2} $1 == "pkgrel" {rel=$2} END {print ver "-" rel}')
        write_pin_record "$image_url" "$image_sha" "$resolved_bubblewrap" "$bubblewrap_sha" "$bubblewrap_pkgver"
    fi
fi

mkdir -m 700 -- "$scratch/gnupg"
gpg --homedir "$scratch/gnupg" --batch --dearmor --output "$scratch/arch-boxes.gpg" "$fixtures/arch-boxes.asc"
gpgv --homedir "$scratch/gnupg" --keyring "$scratch/arch-boxes.gpg" "$downloads/arch.qcow2.sig" "$downloads/arch.qcow2"
(cd "$downloads" && sha256sum arch.qcow2 bubblewrap.pkg.tar.zst) | tee "$evidence/images.sha256"
cp -- "$pins_file" "$evidence/arch-sandbox-pins.json"

seed=$scratch/seed
mkdir -- "$seed"
install -m 755 -- "$mr" "$seed/mr"
install -m 755 -- "$mcp" "$seed/mr-mcp"
install -m 644 -- "$fixtures/arch_sandbox_stages.sh" "$seed/arch_sandbox_stages.sh"
install -m 644 -- "$fixtures/arch_sandbox_guest.sh" "$seed/check.sh"
install -m 644 -- "$downloads"/bubblewrap.pkg.tar.zst{,.sig} "$seed"
if [[ -n ${MR_ARCH_SANDBOX_FAIL_AT:-} ]]; then
    printf '%s\n' "$MR_ARCH_SANDBOX_FAIL_AT" >"$seed/fail-at"
fi
printf 'instance-id: machineroom-arch-sandbox\nlocal-hostname: mr-arch-sandbox\n' > "$seed/meta-data"
printf 'version: 2\nethernets: {}\n' > "$seed/network-config"
# Valid cloud-config for cloud-init 26.x: no empty ssh_genkeytypes.
# Mount the seed early, mask the serial getty that would race ttyS0, then run
# the guest fixture in the foreground from runcmd so cloud-init waits for it.
# A writable ext4 results disk carries diagnosis back to the host.
cat > "$seed/user-data" <<'EOF'
#cloud-config
bootcmd:
  - |
    set -eu
    # Offline VM: do not wait for NTP or a carrier. cloud-final/runcmd otherwise
    # never starts and the host timeout kills QEMU with an empty results disk.
    systemctl mask --runtime systemd-time-wait-sync.service
    systemctl mask --runtime systemd-networkd-wait-online.service
    systemctl mask --runtime serial-getty@ttyS0.service
    systemctl stop systemd-time-wait-sync.service systemd-networkd-wait-online.service \
      serial-getty@ttyS0.service 2>/dev/null || true
    mkdir -p /run/mr-test-seed
    mount -o ro -L cidata /run/mr-test-seed
    if ! id -u mr-check >/dev/null 2>&1; then
      useradd --create-home --shell /usr/bin/nologin mr-check
    fi
runcmd:
  - |
    set -eu
    exec >/dev/ttyS0 2>&1
    results=/run/mr-results
    results_dev=/dev/disk/by-id/virtio-mr-results
    mkdir -p "$results"
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
      [[ -e $results_dev ]] && break
      sleep 0.5
    done
    mkfs.ext4 -F -q -L mr-results "$results_dev"
    mount "$results_dev" "$results"
    export MR_ARCH_SANDBOX_RESULTS=$results
    status=0
    bash /run/mr-test-seed/check.sh || status=$?
    {
      printf 'host_wrapper_status=%s\n' "$status"
      printf 'cloud_init_schema:\n'
      grep -E 'schema|failed schema|Invalid cloud-config' /var/log/cloud-init.log 2>/dev/null || true
      printf '\njournal_cloud_init:\n'
      journalctl --no-pager -u cloud-init-local.service -u cloud-init-main.service \
        -u cloud-init-network.service -u cloud-config.service -u cloud-final.service -n 200 2>/dev/null || true
    } >>"$results/diagnosis.txt"
    sync
    umount "$results" || true
    systemctl --no-block poweroff
    exit "$status"
EOF
bsdtar --format iso9660 --options iso9660:volume-id=cidata -cf "$scratch/seed.iso" -C "$seed" .
qemu-img create -q -f qcow2 -F qcow2 -b "$downloads/arch.qcow2" "$scratch/guest.qcow2"

# Empty raw volume; the guest formats it as ext4 and writes diagnosis files.
truncate -s 32M "$scratch/results.img"

if [[ -f /usr/share/OVMF/OVMF_CODE_4M.fd ]]; then
    firmware=/usr/share/OVMF/OVMF_CODE_4M.fd
    variables=/usr/share/OVMF/OVMF_VARS_4M.fd
else
    firmware=/usr/share/edk2/x64/OVMF_CODE.4m.fd
    variables=/usr/share/edk2/x64/OVMF_VARS.4m.fd
fi
cp -- "$variables" "$scratch/ovmf-vars.fd"
accel=tcg
if [[ -r /dev/kvm && -w /dev/kvm ]]; then
    accel=kvm
fi

set +e
timeout --kill-after=5s 420s qemu-system-x86_64 \
    -machine "q35,accel=$accel" -m 2048 -smp 2 \
    -display none -serial stdio -monitor none -nic none -no-reboot \
    -object rng-random,id=mr-rng,filename=/dev/urandom \
    -device virtio-rng-pci,rng=mr-rng \
    -drive "if=pflash,unit=0,format=raw,readonly=on,file=$firmware" \
    -drive "if=pflash,unit=1,format=raw,file=$scratch/ovmf-vars.fd" \
    -drive "if=virtio,format=qcow2,file=$scratch/guest.qcow2" \
    -drive "if=virtio,format=raw,readonly=on,file=$scratch/seed.iso" \
    -drive "if=none,id=mr-results,format=raw,file=$scratch/results.img,cache=writeback" \
    -device virtio-blk-pci,drive=mr-results,serial=mr-results \
    </dev/null 2>&1 | tee "$evidence/guest-serial.log"
qemu_status=${PIPESTATUS[0]}
set -e

# Harvest diagnosis from the ext4 results volume without root.
cp -- "$scratch/results.img" "$evidence/results.img"
mkdir -p -- "$scratch/extracted"
extract_one() {
    local name=$1
    local tmp=$scratch/extracted/$name
    rm -f -- "$tmp"
    if debugfs -R "stat /$name" "$scratch/results.img" >/dev/null 2>&1; then
        debugfs -R "dump -p /$name $tmp" "$scratch/results.img" >/dev/null 2>&1 || true
        if [[ -f $tmp ]]; then
            cp -- "$tmp" "$evidence/$name"
        fi
    fi
}
for name in last-step steps.log stages.log fail.log diagnosis.txt; do
    extract_one "$name"
done

if [[ -f $evidence/diagnosis.txt ]]; then
    printf 'Guest diagnosis:\n' >&2
    cat "$evidence/diagnosis.txt" >&2
elif [[ -f $evidence/fail.log ]]; then
    printf 'Guest fail marker:\n' >&2
    cat "$evidence/fail.log" >&2
elif [[ -f $evidence/last-step ]]; then
    printf 'Guest stopped after step: %s\n' "$(cat "$evidence/last-step")" >&2
else
    printf 'Guest left no diagnosis on the results volume.\n' >&2
fi

if tr -d '\r' < "$evidence/guest-serial.log" | grep -Fxq 'MACHINEROOM_ARCH_SANDBOX_PASS'; then
    exit 0
fi

printf 'MACHINEROOM_ARCH_SANDBOX_PASS missing; qemu_exit=%s mode=%s\n' "$qemu_status" "$mode" >&2
if [[ -f $evidence/fail.log ]]; then
    cat "$evidence/fail.log" >&2
fi
if [[ -f $evidence/stages.log ]]; then
    printf 'stages:\n' >&2
    cat "$evidence/stages.log" >&2
fi
if [[ -f $evidence/last-step ]]; then
    printf 'last-step=%s\n' "$(cat "$evidence/last-step")" >&2
fi
exit 1
