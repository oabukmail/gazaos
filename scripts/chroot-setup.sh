#!/usr/bin/env bash
set -euo pipefail

# GazaOS 26.04 LTS — Chroot Provisioning Script
# Executed inside the debootstrapped Ubuntu 26.04 LTS (Resolute Raccoon) rootfs.

STAGE="/tmp/gazaos-build"
source "${STAGE}/config/os.conf"

export DEBIAN_FRONTEND=noninteractive
export LC_ALL=C.UTF-8

log() { echo -e "\033[1;36m[GazaOS chroot]\033[0m $*"; }

read_pkg_list() {
    grep -Ev '^\s*(#|$)' "$1" | tr '\n' ' '
}

log "Configuring Ubuntu ${UBUNTU_RELEASE} APT sources and anti-Snap pins..."
cat > /etc/apt/sources.list <<EOF
deb ${UBUNTU_MIRROR} ${UBUNTU_RELEASE} main restricted universe multiverse
deb ${UBUNTU_MIRROR} ${UBUNTU_RELEASE}-updates main restricted universe multiverse
deb ${UBUNTU_MIRROR} ${UBUNTU_RELEASE}-backports main restricted universe multiverse
deb ${UBUNTU_SECURITY_MIRROR} ${UBUNTU_RELEASE}-security main restricted universe multiverse
EOF

# Install APT preferences BEFORE installing any packages
install -Dm644 "${STAGE}/config/apt/nosnap.pref" /etc/apt/preferences.d/nosnap.pref
install -Dm644 "${STAGE}/config/apt/mozilla-firefox.pref" /etc/apt/preferences.d/mozilla-firefox.pref

# Prevent daemons from starting inside chroot
cat > /usr/sbin/policy-rc.d <<'EOF'
#!/bin/sh
exit 101
EOF
chmod +x /usr/sbin/policy-rc.d

apt-get update
apt-get install -y --no-install-recommends ca-certificates curl gnupg dbus locales

# Configure default UTF-8 locale
sed -i 's/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' /etc/locale.gen
locale-gen en_US.UTF-8
update-locale LANG=en_US.UTF-8

# Initialize dbus machine-id temporarily for postinst hooks
dbus-uuidgen > /etc/machine-id
ln -sf /etc/machine-id /var/lib/dbus/machine-id

log "Adding Mozilla APT repository (native .deb Firefox, no Snap)..."
install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://packages.mozilla.org/apt/repo-signing-key.gpg \
    -o /etc/apt/keyrings/packages.mozilla.org.asc
cat > /etc/apt/sources.list.d/mozilla.list <<'EOF'
deb [signed-by=/etc/apt/keyrings/packages.mozilla.org.asc] https://packages.mozilla.org/apt mozilla main
EOF

log "Adding Microsoft APT repository (Visual Studio Code)..."
curl -fsSL https://packages.microsoft.com/keys/microsoft.asc \
    | gpg --dearmor -o /etc/apt/keyrings/microsoft.gpg
cat > /etc/apt/sources.list.d/vscode.list <<'EOF'
deb [arch=amd64 signed-by=/etc/apt/keyrings/microsoft.gpg] https://packages.microsoft.com/repos/code stable main
EOF

apt-get update

log "Installing base system, kernel, live-boot, and firmware..."
# shellcheck disable=SC2046
apt-get install -y $(read_pkg_list "${STAGE}/config/packages/base.list")

log "Installing clean GNOME desktop environment..."
# shellcheck disable=SC2046
apt-get install -y --no-install-recommends $(read_pkg_list "${STAGE}/config/packages/desktop-gnome.list")

log "Installing curated desktop applications (Firefox, LibreOffice, VLC, GIMP, VS Code, Flatpak)..."
# shellcheck disable=SC2046
apt-get install -y $(read_pkg_list "${STAGE}/config/packages/apps.list")

log "Installing Gaza AI voice & OS control stack..."
# shellcheck disable=SC2046
apt-get install -y $(read_pkg_list "${STAGE}/config/packages/ai-voice.list")

log "Installing Calamares GUI installer..."
# shellcheck disable=SC2046
apt-get install -y $(read_pkg_list "${STAGE}/config/packages/installer.list")

# Ensure snapd was never pulled in
if dpkg -l snapd >/dev/null 2>&1; then
    apt-get purge -y snapd || true
fi

log "Enabling Flatpak Flathub repository..."
flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo || true

log "Configuring hostname, Netplan (NetworkManager), and Casper live user..."
echo "${LIVE_HOSTNAME}" > /etc/hostname
cat > /etc/hosts <<EOF
127.0.0.1 localhost
127.0.1.1 ${LIVE_HOSTNAME}
::1       localhost ip6-localhost ip6-loopback
EOF

mkdir -p /etc/netplan
cat > /etc/netplan/01-network-manager-all.yaml <<'EOF'
network:
  version: 2
  renderer: NetworkManager
EOF
chmod 600 /etc/netplan/01-network-manager-all.yaml

cat > /etc/casper.conf <<EOF
export USERNAME="${LIVE_USERNAME}"
export USERFULLNAME="${LIVE_USER_FULLNAME}"
export HOST="${LIVE_HOSTNAME}"
export BUILD_SYSTEM="Ubuntu"
export FLAVOUR="GazaOS"
EOF

log "Applying GazaOS OS branding, wallpapers, icons, and GNOME defaults..."
install -Dm644 "${STAGE}/branding/os-release" /etc/os-release
install -Dm644 "${STAGE}/branding/os-release" /usr/lib/os-release
install -Dm644 "${STAGE}/branding/lsb-release" /etc/lsb-release
install -Dm644 "${STAGE}/branding/issue" /etc/issue
install -Dm644 "${STAGE}/branding/issue" /etc/issue.net

# Icons
install -Dm644 "${STAGE}/branding/logo/gazaos-logo.svg" /usr/share/icons/hicolor/scalable/apps/gazaos-logo.svg
install -Dm644 "${STAGE}/branding/logo/gazaos-logo-light.svg" /usr/share/pixmaps/gazaos-logo-light.svg
gtk-update-icon-cache -f /usr/share/icons/hicolor || true

# Wallpapers
install -Dm644 "${STAGE}/branding/wallpapers/gazaos-day.jpg" /usr/share/backgrounds/gazaos/gazaos-day.jpg
install -Dm644 "${STAGE}/branding/wallpapers/gazaos-night.jpg" /usr/share/backgrounds/gazaos/gazaos-night.jpg
install -Dm644 "${STAGE}/branding/wallpapers/gazaos-wallpapers.xml" /usr/share/gnome-background-properties/gazaos-wallpapers.xml

# GNOME GSettings overrides
install -Dm644 "${STAGE}/branding/gnome/99-gazaos.gschema.override" /usr/share/glib-2.0/schemas/99-gazaos.gschema.override
glib-compile-schemas /usr/share/glib-2.0/schemas

# GazaOS Welcome app (native Rust), first-boot script, and Wayland-safe Calamares wrapper
install -Dm755 "${STAGE}/rust-bin/gazaos-welcome" /usr/local/bin/gazaos-welcome
install -Dm755 "${STAGE}/rootfs-overlay/usr/local/bin/gazaos-firstboot" /usr/local/bin/gazaos-firstboot
install -Dm755 "${STAGE}/rootfs-overlay/usr/local/bin/gazaos-install" /usr/local/bin/gazaos-install
install -Dm644 "${STAGE}/branding/gnome/gazaos-welcome.desktop" /usr/share/applications/gazaos-welcome.desktop
install -Dm644 "${STAGE}/branding/gnome/gazaos-welcome-autostart.desktop" /etc/xdg/autostart/gazaos-welcome.desktop

log "Installing native Rust Gaza AI ('Hey Gaza' — Live Vision, Human Input, Claude 5.6, Gemini 4, GPT-6, Ollama)..."
install -Dm755 "${STAGE}/rust-bin/gaza-ai-daemon" /usr/local/bin/gaza-ai-daemon
install -Dm755 "${STAGE}/rust-bin/gaza-ai-ctl" /usr/local/bin/gaza-ai-ctl
install -Dm755 "${STAGE}/rust-bin/gaza-ai-settings" /usr/local/bin/gaza-ai-settings
install -Dm755 "${STAGE}/rust-bin/gaza-ai-hud" /usr/local/bin/gaza-ai-hud
install -Dm755 "${STAGE}/rust-bin/gaza-ai-popup" /usr/local/bin/gaza-ai-popup
install -Dm755 "${STAGE}/rust-bin/gaza-inputd" /usr/local/bin/gaza-inputd
install -Dm644 "${STAGE}/branding/gnome/gaza-ai-settings.desktop" /usr/share/applications/gaza-ai-settings.desktop
install -Dm644 "${STAGE}/rootfs-overlay/etc/systemd/user/gaza-ai.service" /etc/systemd/user/gaza-ai.service
install -Dm644 "${STAGE}/rootfs-overlay/etc/systemd/system/gaza-inputd.service" /etc/systemd/system/gaza-inputd.service
install -Dm644 "${STAGE}/rootfs-overlay/etc/modules-load.d/gazaos-uinput.conf" /etc/modules-load.d/gazaos-uinput.conf
install -Dm644 "${STAGE}/rootfs-overlay/etc/udev/rules.d/80-gazaos-uinput.rules" /etc/udev/rules.d/80-gazaos-uinput.rules
mkdir -p /etc/systemd/user/default.target.wants /usr/share/gaza-ai/models
ln -sf /etc/systemd/user/gaza-ai.service /etc/systemd/user/default.target.wants/gaza-ai.service

# Built-in GNOME 50 Live Vision & Desktop Agent system extension (zero popups/flashes)
install -Dm644 "${STAGE}/rootfs-overlay/usr/share/gnome-shell/extensions/gaza-agent@gazaos.org/metadata.json" \
    /usr/share/gnome-shell/extensions/gaza-agent@gazaos.org/metadata.json
install -Dm644 "${STAGE}/rootfs-overlay/usr/share/gnome-shell/extensions/gaza-agent@gazaos.org/extension.js" \
    /usr/share/gnome-shell/extensions/gaza-agent@gazaos.org/extension.js

# Live desktop installer shortcut
install -Dm644 "${STAGE}/branding/gnome/install-gazaos.desktop" /usr/share/applications/install-gazaos.desktop
install -Dm755 "${STAGE}/branding/gnome/install-gazaos.desktop" /etc/skel/Desktop/install-gazaos.desktop

log "Installing GazaOS Plymouth boot splash theme..."
mkdir -p /usr/share/plymouth/themes/gazaos
cp -a "${STAGE}/branding/plymouth/gazaos/." /usr/share/plymouth/themes/gazaos/
update-alternatives --install \
    /usr/share/plymouth/themes/default.plymouth default.plymouth \
    /usr/share/plymouth/themes/gazaos/gazaos.plymouth 200
update-alternatives --set default.plymouth /usr/share/plymouth/themes/gazaos/gazaos.plymouth

log "Installing GazaOS GRUB2 graphical theme..."
mkdir -p /boot/grub/themes/gazaos /etc/default/grub.d
cp -a "${STAGE}/branding/grub/gazaos/." /boot/grub/themes/gazaos/
cat > /etc/default/grub.d/99-gazaos.cfg <<'EOF'
GRUB_DISTRIBUTOR="GazaOS"
GRUB_THEME="/boot/grub/themes/gazaos/theme.txt"
GRUB_CMDLINE_LINUX_DEFAULT="quiet splash"
EOF

log "Installing Calamares configuration & GazaOS installer branding..."
rm -rf /etc/calamares
mkdir -p /etc/calamares
cp -a "${STAGE}/calamares/." /etc/calamares/

log "Enabling core system services..."
systemctl enable NetworkManager.service gdm.service ufw.service avahi-daemon.service bluetooth.service cups.service gaza-inputd.service || true

log "Regenerating initramfs with Casper + GazaOS Plymouth splash..."
update-initramfs -u -k all

log "Cleaning temporary files, policy-rc.d, and APT cache..."
rm -f /usr/sbin/policy-rc.d
apt-get autoremove -y
apt-get clean
rm -rf /var/lib/apt/lists/* /tmp/*.deb /var/tmp/* /root/.bash_history
truncate -s 0 /etc/machine-id
rm -f /var/lib/dbus/machine-id

log "Chroot provisioning complete!"
