#!/usr/bin/env bash
set -euo pipefail

# GazaOS 26.04 LTS — QEMU/KVM Live & Install Test Launcher

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
source "${ROOT_DIR}/config/os.conf"

ISO_PATH="${1:-${ROOT_DIR}/dist/${ISO_FILENAME}}"
DISK_PATH="${ROOT_DIR}/work/gazaos-test-disk.qcow2"
RAM_MB="${RAM_MB:-4096}"
CPUS="${CPUS:-4}"

if [[ ! -f "${ISO_PATH}" ]]; then
    echo "ISO not found: ${ISO_PATH}" >&2
    echo "Build the ISO first with: make build-docker (or sudo ./scripts/build-iso.sh)" >&2
    exit 1
fi

if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
    echo "qemu-system-x86_64 is not installed. Install with: sudo apt install qemu-system-x86 ovmf" >&2
    exit 1
fi

mkdir -p "$(dirname "${DISK_PATH}")"
if [[ ! -f "${DISK_PATH}" ]]; then
    echo "Creating 25G virtual disk for Calamares installation testing: ${DISK_PATH}"
    qemu-img create -f qcow2 "${DISK_PATH}" 25G
fi

QEMU_ARGS=(
    -name "${OS_PRETTY_NAME}"
    -m "${RAM_MB}"
    -smp "${CPUS}"
    -cdrom "${ISO_PATH}"
    -drive "file=${DISK_PATH},format=qcow2,if=virtio"
    -boot d
    -vga virtio
    -device intel-hda
    -device hda-duplex
    -netdev "user,id=net0"
    -device "virtio-net-pci,netdev=net0"
)

if [[ -w /dev/kvm ]]; then
    QEMU_ARGS+=(-enable-kvm -cpu host)
else
    echo "Note: /dev/kvm unavailable; running with software TCG emulation."
fi

# Enable UEFI boot when OVMF firmware is present (4MB OVMF requires pflash in QEMU)
for ovmf in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/edk2/ovmf/OVMF_CODE.fd; do
    if [[ -f "${ovmf}" ]]; then
        echo "Using UEFI firmware: ${ovmf}"
        QEMU_ARGS+=(-drive "if=pflash,format=raw,readonly=on,file=${ovmf}")
        break
    fi
done

exec qemu-system-x86_64 "${QEMU_ARGS[@]}"
