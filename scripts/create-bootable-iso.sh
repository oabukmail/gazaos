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
mkdir -p \
    "${ISO_DIR}/casper" \
    "${ISO_DIR}/boot/grub/themes/gazaos" \
    "${ISO_DIR}/boot/grub/fonts" \
    "${ISO_DIR}/EFI/BOOT" \
    "${ISO_DIR}/.disk" \
    "${DIST_DIR}"

# ISO metadata markers used by casper, Ubuntu tools, and GRUB search --file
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

log "Installing GRUB2 BIOS/UEFI modules, fonts, GazaOS theme, and Live boot menu..."
# Copy full GRUB module trees so insmod works cleanly in both Legacy BIOS (VirtualBox) and UEFI
cp -a /usr/lib/grub/i386-pc "${ISO_DIR}/boot/grub/"
cp -a /usr/lib/grub/x86_64-efi "${ISO_DIR}/boot/grub/"

if [[ -f /usr/share/grub/unicode.pf2 ]]; then
    cp -a /usr/share/grub/unicode.pf2 "${ISO_DIR}/boot/grub/fonts/unicode.pf2"
fi

# Generate crisp .pf2 fonts for GazaOS theme if grub-mkfont & DejaVu TTF are present
if command -v grub-mkfont >/dev/null 2>&1; then
    for ttf in /usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf; do
        if [[ -f "${ttf}" ]]; then
            base="$(basename "${ttf}" .ttf)"
            for sz in 12 14 16 28; do
                grub-mkfont -s "${sz}" -o "${ISO_DIR}/boot/grub/themes/gazaos/${base}-${sz}.pf2" "${ttf}" || true
            done
        fi
    done
fi

cp -a "${ROOT_DIR}/branding/grub/gazaos/." "${ISO_DIR}/boot/grub/themes/gazaos/"

cat > "${ISO_DIR}/boot/grub/grub.cfg" <<EOF
set default=0
set timeout=8

if loadfont /boot/grub/fonts/unicode.pf2 ; then
    insmod all_video
    insmod gfxterm
    insmod gfxmenu
    insmod png
    insmod jpeg
    set gfxmode=auto
    terminal_output gfxterm
    if [ -f /boot/grub/themes/gazaos/theme.txt ]; then
        set theme=/boot/grub/themes/gazaos/theme.txt
    fi
fi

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

menuentry "${OS_PRETTY_NAME} (Verbose / Serial Console)" {
    linux /casper/vmlinuz boot=casper console=ttyS0,115200 console=tty0 ---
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

# Early GRUB configs: locate ISO reliably via /.disk/info (works on VirtualBox BIOS, UEFI, QEMU & USB)
EFI_EMBED_CFG="${WORK_DIR}/grub-efi-embed.cfg"
cat > "${EFI_EMBED_CFG}" <<EOF
search --no-floppy --set=root --file /.disk/info
set prefix=(\$root)/boot/grub
configfile (\$root)/boot/grub/grub.cfg
EOF

BIOS_EMBED_CFG="${WORK_DIR}/grub-bios-embed.cfg"
cat > "${BIOS_EMBED_CFG}" <<EOF
search --no-floppy --set=root --file /.disk/info
set prefix=(\$root)/boot/grub
insmod normal
normal
EOF

log "Building UEFI (x86_64-efi) El Torito boot image..."
EFI_BOOT_FILE="${WORK_DIR}/BOOTX64.EFI"
grub-mkstandalone \
    --format=x86_64-efi \
    --output="${EFI_BOOT_FILE}" \
    --locales="" \
    --fonts="" \
    "boot/grub/grub.cfg=${EFI_EMBED_CFG}"

# Place BOOTX64.EFI both inside the ISO /EFI/BOOT tree (for Rufus/Windows USB tools) and inside efi.img
cp "${EFI_BOOT_FILE}" "${ISO_DIR}/EFI/BOOT/BOOTX64.EFI"

# Format a spec-compliant FAT16 EFI System Partition (FAT32 requires >=32.5 MiB; OVMF rejects undersized FAT32)
EFI_IMG="${WORK_DIR}/efi.img"
rm -f "${EFI_IMG}"
dd if=/dev/zero of="${EFI_IMG}" bs=1M count=16 status=none
mkfs.vfat -F 16 -n GAZAOS_EFI "${EFI_IMG}"
mmd -i "${EFI_IMG}" ::/EFI ::/EFI/BOOT
mcopy -i "${EFI_IMG}" "${EFI_BOOT_FILE}" ::/EFI/BOOT/BOOTX64.EFI

log "Building Legacy BIOS (i386-pc) El Torito boot image with grub-mkimage..."
BIOS_CORE="${WORK_DIR}/core.img"
grub-mkimage \
    --format=i386-pc \
    --output="${BIOS_CORE}" \
    --prefix=/boot/grub \
    --config="${BIOS_EMBED_CFG}" \
    biosdisk iso9660 part_gpt part_msdos fat \
    search search_fs_file search_label \
    normal configfile linux test echo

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
        -e '--interval:appended_partition_2:all::' \
        -no-emul-boot \
    -append_partition 2 0xef "${EFI_IMG}" \
    -isohybrid-gpt-basdat \
    "${ISO_DIR}"

(
    cd "${DIST_DIR}"
    sha256sum "${ISO_FILENAME}" > "${ISO_FILENAME}.sha256"
)

ls -lh "${OUTPUT_ISO}" "${OUTPUT_ISO}.sha256"
