# GazaOS 26.04 LTS (Olive)

A clean, modern, **Ubuntu 26.04 LTS (`resolute` / Resolute Raccoon)** desktop operating system featuring **Linux 7.0**, **GNOME 50 on Wayland**, native `.deb` & Flatpak/Flathub app management (zero Snap bloat), a custom Mediterranean day/night visual identity, animated Plymouth boot splash, custom GRUB2 theme, and the Qt6 Calamares GUI installer.

---

## Key Features

- **Gaza AI Continuous Multilingual Voice Control (`"Hey Gaza"` / `"يا غزة"`) — 100% Native Rust + GTK4/Libadwaita** — Always-on, low-memory compiled Rust voice daemon (`gaza-ai.service`, `Super+Space` push-to-talk) supporting **all languages** (auto-detected via multilingual Whisper + script-aware TTS + multilingual AI prompt). Say your customizable wake hotword once (default `"hey gaza"`) and keep talking naturally in a **continuous multi-turn conversation**—you only need to say the hotword again after **10 seconds of silence** (configurable in native **Gaza AI Settings**, CLI, or by voice). Controls the full OS (apps, audio, media, brightness, themes, Wi-Fi/Bluetooth, files, web search, power & shell with safety confirmations), powered by **Anthropic Claude 5.6 (`claude-sonnet-5-6`, `claude-opus-5-6`, `claude-fable-5-2`, `claude-haiku-5-5`)**, **Google Gemini (`gemini-helium`, `gemini-4-neon`, `gemini-4-carbon`, `gemini-4-hydrogen`)**, **OpenAI (`gpt-6.2-sol`, `gpt-6.3-astra`, `gpt-6.1-terra`)**, **local offline Ollama (`gemma4:e4b`, `qwen4:35b-a3b`)**, or the **offline built-in engine**, with local SQLite **behavior learning** and **native GTK4/Libadwaita proactive suggestion popups**.
- **Ubuntu 26.04 LTS (Resolute Raccoon) Base** — Linux kernel 7.0, modern hardware firmware, Rust-hardened system utilities, and standard security support through 2031.
- **Refined GNOME 50 Desktop (Wayland-Native)** — Ships GNOME 50 with Ubuntu 26.04's modern GTK4/Libadwaita core apps (`ptyxis` terminal, `loupe` image viewer, `papers` document viewer), adaptive Day & Night wallpapers, `Yaru-sage` emerald/olive accent, floating bottom dock, and Inter & JetBrains Mono typography.
- **Flatpak + Flathub Pre-Enabled (No Snap)** — `snapd` is APT-pinned to `-10`; Firefox is installed natively from Mozilla's official APT repository; GNOME Software ships with the Flatpak plugin and Flathub pre-configured.
- **Curated Applications** — Firefox (native `.deb`), LibreOffice, VLC, GIMP, Visual Studio Code (official Microsoft APT repo), GParted, GNOME Tweaks, and native GTK4/Libadwaita **GazaOS Welcome** & **Gaza AI Settings** built-in apps.
- **Calamares GUI Installer (Qt6 / Wayland-Safe)** — Boot into a full Live desktop session (`Try GazaOS`) and install to disk with UEFI & Legacy BIOS support, ext4/Btrfs/XFS, and optional LUKS full-disk encryption via `/usr/local/bin/gazaos-install`.
- **Custom Boot Experience** — Custom GRUB2 graphical menu (`branding/grub/gazaos/`) and animated Plymouth boot splash (`branding/plymouth/gazaos/`) with LUKS password dialog support.
- **Hybrid Bootable ISO + GitHub Actions CI** — Builds a hybrid `x86_64` ISO on `ubuntu-26.04` runners or Docker, bootable on UEFI & BIOS hardware, USB drives, QEMU, and VirtualBox.

---

## Project Structure

```text
gazaos/
├── gaza-os-rs/                      # 100% Native Rust + GTK4/Libadwaita (zero external crates!) OS AI & Desktop Suite
│   ├── Cargo.toml                   # Compiles 5 native ELF binaries (zero browser/webpage UI)
│   ├── build.rs                     # Compiles & links native GTK4/Libadwaita UI (ui/gaza_ui.c)
│   ├── ui/gaza_ui.c                 # Native Libadwaita Preferences, Welcome, and Suggestion Popup windows
│   ├── src/
│   │   ├── brain.rs                 # Claude 5.6, Gemini 4/Helium, OpenAI GPT-6.2, Ollama Gemma 4 & offline NLU
│   │   ├── config.rs                # Customizable hotword ("hey gaza"), provider keys, quiet hours
│   │   ├── ffi.rs                   # Rust C-ABI bridge for the native GTK4/Libadwaita UI
│   │   ├── voice.rs                 # Fuzzy hotword matcher, PipeWire mic capture, whisper.cpp, TTS
│   │   ├── memory.rs                # Local SQLite behavior logger, habit & co-occurrence learner
│   │   ├── os_controller.rs         # Full GNOME 50 / PipeWire / NetworkManager / /proc / shell control + safety gate
│   │   ├── proactive.rs             # Polite proactive suggestion engine with cooldowns & mute
│   │   ├── daemon.rs                # Multi-threaded voice listener + /proc behavior observer
│   │   └── bin/                     # gaza-ai-daemon, gaza-ai-ctl, gaza-ai-popup, gaza-ai-settings, gazaos-welcome
│   └── tests/integration.rs         # End-to-end Rust tests (Claude 5.6, Gemini 4, GPT-6.2, hotword, OS control, habits)
├── config/
│   ├── os.conf                      # Central OS metadata (Ubuntu 26.04 / resolute), ISO filename
│   ├── apt/                         # Anti-Snap pin & Mozilla native Firefox pin
│   └── packages/                    # Curated package lists (base, desktop-gnome, apps, ai-voice, installer)
├── branding/
│   ├── os-release / lsb-release     # OS identity files (UBUNTU_CODENAME=resolute)
│   ├── logo/                        # GazaOS SVG emblem & light wordmark
│   ├── wallpapers/                  # Custom Day & Night wallpapers + GNOME XML
│   ├── gnome/                       # 99-gazaos.gschema.override & desktop launchers
│   ├── plymouth/gazaos/             # Animated Plymouth boot splash theme
│   └── grub/gazaos/                 # Custom GRUB2 graphical boot menu theme
├── calamares/
│   ├── settings.conf                # Installer sequence & post-install hooks
│   ├── branding/gazaos/             # GazaOS installer branding & QML slideshow
│   └── modules/                     # Partition, users, unpackfs, bootloader, cleanup
├── rootfs-overlay/
│   ├── etc/systemd/user/            # Auto-enabled gaza-ai.service
│   └── usr/local/bin/               # gazaos-firstboot & gazaos-install (Wayland Calamares wrapper)
├── scripts/
│   ├── build-iso.sh                 # Compiles Rust binaries + debootstrap + chroot + ISO builder
│   ├── chroot-setup.sh              # System provisioning inside Ubuntu 26.04 chroot
│   ├── create-bootable-iso.sh       # SquashFS + hybrid UEFI/BIOS xorriso ISO packager
│   ├── convert-assets.sh            # Renders PNG assets for Plymouth, GRUB2 & Calamares
│   ├── test-qemu.sh                 # Launches ISO in QEMU/KVM (UEFI/BIOS)
│   └── validate.sh                  # Static, YAML, XML, and Rust cargo test validation suite
├── docker/Dockerfile                # Reproducible Ubuntu 26.04 + Rust ISO builder container
├── .github/workflows/build-iso.yml  # CI validation + automated ISO build & GitHub Release
└── Makefile                         # Convenience build/test targets
```

---

## Quick Start

### 1. Validate Configuration & Scripts
```bash
make validate
```

### 2. Build the Bootable ISO

**Option A — Using Docker (recommended on any Linux host):**
```bash
make build-docker
```

**Option B — Directly on an Ubuntu 26.04 host:**
```bash
sudo apt-get update && sudo apt-get install -y \
  debootstrap squashfs-tools xorriso grub-common grub2-common \
  grub-pc-bin grub-efi-amd64-bin mtools dosfstools librsvg2-bin python3-pil
make build
```

**Option C — Automated GitHub Actions Build:**
Push this repository to GitHub and trigger **Actions → Build GazaOS ISO → Run workflow** (or push a tag like `v26.04.0` to automatically attach the `.iso` and `.sha256` to a GitHub Release).

The finished ISO and SHA-256 checksum are output to:
```text
dist/gazaos-26.04-olive-amd64.iso
dist/gazaos-26.04-olive-amd64.iso.sha256
```

### 3. Test in QEMU / KVM
```bash
make test-qemu
```

### 4. Write to a USB Drive
```bash
sudo dd if=dist/gazaos-26.04-olive-amd64.iso of=/dev/sdX bs=4M status=progress oflag=sync
```
*(Replace `/dev/sdX` with your actual USB block device.)*

---

## Customization Guide

- **Add or remove apps:** Edit `config/packages/apps.list` or `config/packages/desktop-gnome.list`.
- **Change OS name/version:** Update `config/os.conf`, `branding/os-release`, `branding/lsb-release`, and `calamares/branding/gazaos/branding.desc`.
- **Swap wallpapers or logo:** Replace files in `branding/wallpapers/` or `branding/logo/`, then run `make assets`.
- **Adjust GNOME 50 defaults:** Edit `branding/gnome/99-gazaos.gschema.override`.
