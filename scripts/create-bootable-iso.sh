#!/usr/bin/env bash
set -euo pipefail

# GazaOS 26.04 LTS — SquashFS & Hybrid UEFI + Legacy BIOS ISO Packager

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
source "${ROOT_DIR}/config/os.conf"

WORK_DIR="${WORK_DIR:-${ROOT_DIR}/work}"
CHROOT_DIR="${CHROOT_DIR:-${WORK_DIR}/chroot}"
ISO_DIR="${ISO_DIR:-${WORK_DIR}/iso}"
DIST_DIR="${DIST_DIR:-${ROOT_DIR}/dist}"

log() { echo -e "\033[1;32m[GazaOS ISO]\033[0m $*"; }

rm -rf "${ISO_DIR}"
mkdir -p "${ISO_DIR}/casper" "${ISO_DIR}/boot/grub/themes/gazaos" "${ISO_DIR}/.disk" "${DIST_DIR}"

# ISO metadata markers used by casper and Ubuntu tools
echo "${OS_PRETTY_NAME} - Release ${ARCH} ($(date -u +%Y%m%d))" > "${ISO_DIR}/.disk/info"
touch "${ISO_DIR}/.disk/base_installable"
echo "full_cd/single" > "${ISO_DIR}/.disk/cd_type"

log "Copying Linux kernel and initramfs into ISO casper/..."
VMLINUZ="$(find "${CHROOT_DIR}/boot" -maxdepth 1 -name 'vmlinuz-*' | sort -V | tail -n 1)"
INITRD="$(find "${CHROOT_DIR}/boot" -maxdepth 1 -name 'initrd.img-*' | sort -V | tail -n 1)"
cp -v "${VMLINUZ}" "${ISO_DIR}/casper/vmlinuz"
cp -v "${INITRD}" "${ISO_DIR}/casper/initrd"

log "Generating package manifests..."
# shellcheck disable=SC2016
chroot "${CHROOT_DIR}" dpkg-query -W --showformat='${Package} ${Version}\n' \
    > "${ISO_DIR}/casper/filesystem.manifest"
cp "${ISO_DIR}/casper/filesystem.manifest" "${ISO_DIR}/casper/filesystem.manifest-desktop"
sed -i -E '/^(calamares|casper|discover|laptop-detect|live-)/d' \
    "${ISO_DIR}/casper/filesystem.manifest-desktop"

log "Compressing root filesystem into SquashFS (${SQUASHFS_COMP})..."
mksquashfs "${CHROOT_DIR}" "${ISO_DIR}/casper/filesystem.squashfs" \
    -comp "${SQUASHFS_COMP}" \
    -e boot/efi \
    -noappend

du -sx --block-size=1 "${CHROOT_DIR}" | cut -f1 > "${ISO_DIR}/casper/filesystem.size"

log "Installing GazaOS GRUB2 graphical theme and Live boot menu..."
cp -a "${ROOT_DIR}/branding/grub/gazaos/." "${ISO_DIR}/boot/grub/themes/gazaos/"

cat > "${ISO_DIR}/boot/grub/grub.cfg" <<EOF
insmod all_video
insmod gfxterm
insmod png
insmod jpeg
set gfxmode=auto
terminal_output gfxterm

set theme=/boot/grub/themes/gazaos/theme.txt
set timeout=10
set default=0

menuentry "Try or Install ${OS_PRETTY_NAME}" {
    set gfxpayload=keep
    linux /casper/vmlinuz boot=casper quiet splash ---
    initrd /casper/initrd
}

menuentry "${OS_PRETTY_NAME} (Safe Graphics)" {
    set gfxpayload=keep
    linux /casper/vmlinuz boot=casper nomodeset ---
    initrd /casper/initrd
}

menuentry "Check Disc Integrity" {
    set gfxpayload=keep
    linux /casper/vmlinuz boot=casper integrity-check quiet splash ---
    initrd /casper/initrd
}

if [ "\${grub_platform}" = "efi" ]; then
    menuentry "UEFI Firmware Settings" {
        fwsetup
    }
fi
EOF

# Embedded config locating the ISO by volume label
EMBED_CFG="${WORK_DIR}/grub-embed.cfg"
cat > "${EMBED_CFG}" <<EOF
search --no-floppy --set=root --label ${ISO_VOLUME_ID}
set prefix=(\$root)/boot/grub
configfile /boot/grub/grub.cfg
EOF

log "Building UEFI (x86_64-efi) El Torito boot image..."
EFI_BOOT_FILE="${WORK_DIR}/BOOTX64.EFI"
grub-mkstandalone \
    --format=x86_64-efi \
    --output="${EFI_BOOT_FILE}" \
    --locales="" \
    --fonts="" \
    "boot/grub/grub.cfg=${EMBED_CFG}"

dd if=/dev/zero of="${ISO_DIR}/boot/grub/efi.img" bs=1M count=10 status=none
mformat -i "${ISO_DIR}/boot/grub/efi.img" -F ::
mmd -i "${ISO_DIR}/boot/grub/efi.img" ::/EFI ::/EFI/BOOT
mcopy -i "${ISO_DIR}/boot/grub/efi.img" "${EFI_BOOT_FILE}" ::/EFI/BOOT/BOOTX64.EFI

log "Building Legacy BIOS (i386-pc) El Torito boot image..."
BIOS_CORE="${WORK_DIR}/core.img"
grub-mkstandalone \
    --format=i386-pc \
    --output="${BIOS_CORE}" \
    --install-modules="linux normal iso9660 biosdisk memdisk search tar ls" \
    --modules="linux normal iso9660 biosdisk search" \
    --locales="" \
    --fonts="" \
    "boot/grub/grub.cfg=${EMBED_CFG}"

cat /usr/lib/grub/i386-pc/cdboot.img "${BIOS_CORE}" > "${ISO_DIR}/boot/grub/bios.img"

log "Generating ISO MD5 checksum manifest..."
(
    cd "${ISO_DIR}"
    find . -type f ! -name 'md5sum.txt' ! -path './boot/grub/*' -print0 \
        | xargs -0 md5sum > md5sum.txt
)

OUTPUT_ISO="${DIST_DIR}/${ISO_FILENAME}"
log "Creating hybrid bootable ISO with xorriso -> ${OUTPUT_ISO}"
xorriso \
    -as mkisofs \
    -iso-level 3 \
    -full-iso9660-filenames \
    -volid "${ISO_VOLUME_ID}" \
    -output "${OUTPUT_ISO}" \
    -eltorito-boot boot/grub/bios.img \
        -no-emul-boot \
        -boot-load-size 4 \
        -boot-info-table \
        --eltorito-catalog boot/grub/boot.cat \
        --grub2-boot-info \
        --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img \
    -eltorito-alt-boot \
        -e boot/grub/efi.img \
        -no-emul-boot \
    -append_partition 2 0xef "${ISO_DIR}/boot/grub/efi.img" \
    -isohybrid-gpt-basdat \
    "${ISO_DIR}"

(
    cd "${DIST_DIR}"
    sha256sum "${ISO_FILENAME}" > "${ISO_FILENAME}.sha256"
)

ls -lh "${OUTPUT_ISO}" "${OUTPUT_ISO}.sha256"
