#!/usr/bin/env bash
set -euo pipefail

# GazaOS 26.04 LTS (Olive) — End-to-End Bootable Live ISO Builder
# Must be run as root (either via `sudo ./scripts/build-iso.sh` or `make build-docker`).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
source "${ROOT_DIR}/config/os.conf"

WORK_DIR="${WORK_DIR:-${ROOT_DIR}/work}"
CHROOT_DIR="${WORK_DIR}/chroot"
ISO_DIR="${WORK_DIR}/iso"
DIST_DIR="${DIST_DIR:-${ROOT_DIR}/dist}"

log() { echo -e "\033[1;32m[GazaOS]\033[0m $*"; }
err() { echo -e "\033[1;31m[GazaOS ERROR]\033[0m $*" >&2; }

if [[ "${EUID}" -ne 0 ]]; then
    err "This script must run as root (for debootstrap, chroot, and bind mounts)."
    err "Run: sudo ./scripts/build-iso.sh   OR   make build-docker"
    exit 1
fi

REQUIRED_CMDS=(debootstrap mksquashfs xorriso grub-mkstandalone grub-mkimage mformat mmd mcopy cargo python3)
for cmd in "${REQUIRED_CMDS[@]}"; do
    if ! command -v "${cmd}" >/dev/null 2>&1; then
        err "Missing required host tool: ${cmd}"
        err "Install build dependencies or use: make build-docker"
        exit 1
    fi
done

unmount_chroot() {
    set +e
    for mp in dev/pts dev proc sys run; do
        if mountpoint -q "${CHROOT_DIR}/${mp}" 2>/dev/null; then
            umount -lf "${CHROOT_DIR}/${mp}" || true
        fi
    done
}
trap unmount_chroot EXIT INT TERM

log "Building ${OS_PRETTY_NAME} (${ARCH})..."
mkdir -p "${WORK_DIR}" "${DIST_DIR}"

log "Step 1/6: Generating Plymouth, GRUB2, and Calamares PNG assets..."
python3 "${SCRIPT_DIR}/convert-assets.sh"

log "Step 2/6: Compiling native Rust GazaOS binaries (gaza-ai & gazaos-welcome)..."
cargo build --release --manifest-path "${ROOT_DIR}/gaza-os-rs/Cargo.toml"

log "Step 3/6: Bootstrapping Ubuntu ${UBUNTU_RELEASE} (${ARCH}) base rootfs..."
if [[ -d "${CHROOT_DIR}" ]]; then
    unmount_chroot
    rm -rf "${CHROOT_DIR}"
fi
mkdir -p "${CHROOT_DIR}"

debootstrap \
    --arch="${ARCH}" \
    --variant=minbase \
    --components=main,restricted,universe,multiverse \
    "${UBUNTU_RELEASE}" \
    "${CHROOT_DIR}" \
    "${UBUNTU_MIRROR}"

log "Step 4/6: Staging GazaOS configs, branding, Calamares, overlay, and Rust binaries into chroot..."
STAGE_DIR="${CHROOT_DIR}/tmp/gazaos-build"
mkdir -p "${STAGE_DIR}/rust-bin"
cp -a "${ROOT_DIR}/config" "${STAGE_DIR}/"
cp -a "${ROOT_DIR}/branding" "${STAGE_DIR}/"
cp -a "${ROOT_DIR}/calamares" "${STAGE_DIR}/"
cp -a "${ROOT_DIR}/rootfs-overlay" "${STAGE_DIR}/"
cp -a "${SCRIPT_DIR}/chroot-setup.sh" "${STAGE_DIR}/chroot-setup.sh"
for bin in gaza-ai-daemon gaza-ai-ctl gaza-ai-popup gaza-ai-settings gaza-ai-hud gazaos-welcome gaza-inputd; do
    cp -a "${ROOT_DIR}/gaza-os-rs/target/release/${bin}" "${STAGE_DIR}/rust-bin/${bin}"
done
chmod +x "${STAGE_DIR}/chroot-setup.sh"

# DNS resolution inside chroot
cp -L /etc/resolv.conf "${CHROOT_DIR}/etc/resolv.conf"

# Mount virtual filesystems
mount --bind /dev "${CHROOT_DIR}/dev"
mount --bind /dev/pts "${CHROOT_DIR}/dev/pts"
mount -t proc proc "${CHROOT_DIR}/proc"
mount -t sysfs sysfs "${CHROOT_DIR}/sys"
mount --bind /run "${CHROOT_DIR}/run"

log "Step 5/6: Running GazaOS chroot system setup..."
chroot "${CHROOT_DIR}" /usr/bin/env -i \
    HOME=/root \
    TERM="${TERM:-xterm-256color}" \
    PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    DEBIAN_FRONTEND=noninteractive \
    LC_ALL=C.UTF-8 \
    /tmp/gazaos-build/chroot-setup.sh

unmount_chroot
rm -rf "${STAGE_DIR}"

log "Step 6/6: Packaging SquashFS and creating hybrid UEFI/BIOS bootable ISO..."
export WORK_DIR CHROOT_DIR ISO_DIR DIST_DIR
"${SCRIPT_DIR}/create-bootable-iso.sh"

log "Build complete! ISO ready at: ${DIST_DIR}/${ISO_FILENAME}"
