#!/usr/bin/env bash
# Boot Arch's signed stock kernel in a disposable, offline VM.
set -euo pipefail

if [[ $# != 3 ]]; then
    printf 'Usage: %s MR MR_MCP EVIDENCE_DIR\n' "$0" >&2
    exit 2
fi
for tool in bsdtar gpg gpgv qemu-img qemu-system-x86_64; do
    command -v "$tool" >/dev/null || {
        printf 'Missing Arch VM prerequisite: %s\n' "$tool" >&2
        exit 3
    }
done

mr=$(realpath -e -- "$1")
mcp=$(realpath -e -- "$2")
mkdir -p -- "$3"
evidence=$(realpath -e -- "$3")
fixtures=$(dirname "$(realpath -- "$0")")/fixtures
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

if [[ -n ${MR_ARCH_VM_CACHE:-} ]]; then
    downloads=$(realpath -e -- "$MR_ARCH_VM_CACHE")
else
    downloads=$scratch
    archive=https://fastly.mirror.pkgbuild.com/images/latest/Arch-Linux-x86_64-cloudimg.qcow2
    curl_options=(--fail --silent --show-error --location --proto '=https' --proto-redir '=https' --retry 2)
    curl "${curl_options[@]}" --retry-max-time 480 --max-time 480 "$archive" -o "$downloads/arch.qcow2"
    curl "${curl_options[@]}" --max-time 60 "$archive.sig" -o "$downloads/arch.qcow2.sig"
    package=$(curl "${curl_options[@]}" --max-time 60 --write-out '%{url_effective}' \
        https://archlinux.org/packages/extra/x86_64/bubblewrap/download/ -o "$downloads/bubblewrap.pkg.tar.zst")
    curl "${curl_options[@]}" --max-time 60 "$package.sig" -o "$downloads/bubblewrap.pkg.tar.zst.sig"
fi

mkdir -m 700 -- "$scratch/gnupg"
gpg --homedir "$scratch/gnupg" --batch --dearmor --output "$scratch/arch-boxes.gpg" "$fixtures/arch-boxes.asc"
gpgv --homedir "$scratch/gnupg" --keyring "$scratch/arch-boxes.gpg" "$downloads/arch.qcow2.sig" "$downloads/arch.qcow2"
(cd "$downloads" && sha256sum arch.qcow2 bubblewrap.pkg.tar.zst) | tee "$evidence/images.sha256"

seed=$scratch/seed
mkdir -- "$seed"
install -m 755 -- "$mr" "$seed/mr"
install -m 755 -- "$mcp" "$seed/mr-mcp"
install -m 644 -- "$fixtures/arch_sandbox_guest.sh" "$seed/check.sh"
install -m 644 -- "$downloads"/bubblewrap.pkg.tar.zst{,.sig} "$seed"
printf 'instance-id: machineroom-arch-sandbox\nlocal-hostname: mr-arch-sandbox\n' > "$seed/meta-data"
printf 'version: 2\nethernets: {}\n' > "$seed/network-config"
cat > "$seed/user-data" <<'EOF'
#cloud-config
ssh_genkeytypes: []
bootcmd:
  - |
    set -eu
    mkdir -p /run/mr-test-seed
    mount -o ro -L cidata /run/mr-test-seed
    useradd --create-home --shell /usr/bin/nologin mr-check
    systemd-run --no-block --unit=mr-arch-sandbox /bin/bash -c '
      exec > /dev/ttyS0 2>&1
      trap "systemctl --no-block poweroff" EXIT
      bash /run/mr-test-seed/check.sh
    '
EOF
bsdtar --format iso9660 --options iso9660:volume-id=cidata -cf "$scratch/seed.iso" -C "$seed" .
qemu-img create -q -f qcow2 -F qcow2 -b "$downloads/arch.qcow2" "$scratch/guest.qcow2"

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

timeout --kill-after=5s 420s qemu-system-x86_64 \
    -machine "q35,accel=$accel" -m 2048 -smp 2 \
    -display none -serial stdio -monitor none -nic none -no-reboot \
    -object rng-random,id=mr-rng,filename=/dev/urandom \
    -device virtio-rng-pci,rng=mr-rng \
    -drive "if=pflash,unit=0,format=raw,readonly=on,file=$firmware" \
    -drive "if=pflash,unit=1,format=raw,file=$scratch/ovmf-vars.fd" \
    -drive "if=virtio,format=qcow2,file=$scratch/guest.qcow2" \
    -drive "if=virtio,format=raw,readonly=on,file=$scratch/seed.iso" \
    </dev/null 2>&1 | tee "$evidence/guest-serial.log"

tr -d '\r' < "$evidence/guest-serial.log" | grep -Fx 'MACHINEROOM_ARCH_SANDBOX_PASS'
