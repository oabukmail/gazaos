#!/usr/bin/env bash
set -euo pipefail

# GazaOS Static & Structural Validation Suite
# Validates shell scripts, Python code, YAML/Calamares configs, XML, desktop entries, and branding assets.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

PASS=0
FAIL=0

ok()   { echo -e "  \033[1;32m[PASS]\033[0m $*"; PASS=$((PASS + 1)); }
fail() { echo -e "  \033[1;31m[FAIL]\033[0m $*"; FAIL=$((FAIL + 1)); }

echo "=== GazaOS Build System Validation ==="

PY_BIN="python3"
if ! python3 -c "import yaml" 2>/dev/null && /usr/bin/python3 -c "import yaml" 2>/dev/null; then
    PY_BIN="/usr/bin/python3"
fi

echo "[1/8] Checking shell script syntax (bash -n)..."
for shfile in \
    "${ROOT_DIR}/scripts/build-iso.sh" \
    "${ROOT_DIR}/scripts/chroot-setup.sh" \
    "${ROOT_DIR}/scripts/create-bootable-iso.sh" \
    "${ROOT_DIR}/scripts/test-qemu.sh" \
    "${ROOT_DIR}/scripts/validate.sh" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gazaos-firstboot" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gazaos-install" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gaza-ai-daemon" \
    "${ROOT_DIR}/config/os.conf"; do
    if bash -n "${shfile}"; then
        ok "bash -n: ${shfile#"${ROOT_DIR}"/}"
    else
        fail "bash -n failed: ${shfile#"${ROOT_DIR}"/}"
    fi
done

echo "[2/8] Checking Python script & Gaza AI package syntax..."
for pyfile in \
    "${ROOT_DIR}/scripts/convert-assets.sh" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gazaos-welcome" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gaza-ai-ctl" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gaza-ai-settings" \
    "${ROOT_DIR}/rootfs-overlay/usr/local/bin/gaza-ai-popup" \
    "${ROOT_DIR}/rootfs-overlay/usr/lib/gaza-ai/gaza_ai"/*.py \
    "${ROOT_DIR}/tests/test_gaza_ai.py"; do
    if "${PY_BIN}" -m py_compile "${pyfile}"; then
        ok "py_compile: ${pyfile#"${ROOT_DIR}"/}"
    else
        fail "py_compile failed: ${pyfile#"${ROOT_DIR}"/}"
    fi
done

echo "[3/8] Validating Calamares YAML configs & module references..."
if "${PY_BIN}" - "${ROOT_DIR}" <<'PYEOF'
import sys
from pathlib import Path
import yaml

root = Path(sys.argv[1])
yaml_files = (
    list((root / "calamares").rglob("*.conf"))
    + list((root / "calamares").rglob("*.desc"))
    + list((root / ".github").rglob("*.yml"))
)
errors = []
for yf in sorted(yaml_files):
    try:
        data = yaml.safe_load(yf.read_text(encoding="utf-8"))
        if data is None:
            errors.append(f"Empty YAML: {yf}")
    except Exception as e:
        errors.append(f"Invalid YAML {yf}: {e}")

# Verify branding assets referenced in branding.desc exist
branding_desc = yaml.safe_load((root / "calamares/branding/gazaos/branding.desc").read_text(encoding="utf-8"))
branding_dir = root / "calamares/branding/gazaos"
for key, img in branding_desc.get("images", {}).items():
    if not (branding_dir / img).exists():
        errors.append(f"Missing Calamares branding image ({key}): {branding_dir / img}")
slideshow = branding_desc.get("slideshow")
if slideshow and not (branding_dir / slideshow).exists():
    errors.append(f"Missing Calamares slideshow: {branding_dir / slideshow}")

# Verify custom shellprocess instance config exists
settings = yaml.safe_load((root / "calamares/settings.conf").read_text(encoding="utf-8"))
for inst in settings.get("instances", []):
    cfg = inst.get("config")
    if cfg and not (root / "calamares/modules" / cfg).exists():
        errors.append(f"Missing Calamares instance config: {cfg}")

if errors:
    for e in errors:
        print(f"ERROR: {e}", file=sys.stderr)
    sys.exit(1)
print(f"Parsed and cross-checked {len(yaml_files)} YAML files successfully.")
PYEOF
then
    ok "All Calamares & GitHub Actions YAML files valid"
else
    fail "YAML validation failed"
fi

echo "[4/8] Validating XML & SVG assets..."
if "${PY_BIN}" - "${ROOT_DIR}" <<'PYEOF'
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path(sys.argv[1])
xml_files = list((root / "branding").rglob("*.xml")) + list((root / "branding").rglob("*.svg"))
for xf in sorted(xml_files):
    ET.parse(xf)
print(f"Validated {len(xml_files)} XML/SVG files.")
PYEOF
then
    ok "All XML and SVG files well-formed"
else
    fail "XML/SVG parsing failed"
fi

echo "[5/8] Checking branding images, Plymouth/GRUB themes & Gaza AI service..."
REQUIRED_ASSETS=(
    "branding/wallpapers/gazaos-day.jpg"
    "branding/wallpapers/gazaos-night.jpg"
    "branding/plymouth/gazaos/gazaos.plymouth"
    "branding/plymouth/gazaos/gazaos.script"
    "branding/plymouth/gazaos/logo.png"
    "branding/plymouth/gazaos/progress_box.png"
    "branding/plymouth/gazaos/progress_bar.png"
    "branding/plymouth/gazaos/entry.png"
    "branding/plymouth/gazaos/lock.png"
    "branding/plymouth/gazaos/bullet.png"
    "branding/grub/gazaos/theme.txt"
    "branding/grub/gazaos/background.png"
    "branding/grub/gazaos/select_c.png"
    "branding/gnome/99-gazaos.gschema.override"
    "branding/os-release"
    "branding/lsb-release"
    "rootfs-overlay/etc/systemd/user/gaza-ai.service"
)
for asset in "${REQUIRED_ASSETS[@]}"; do
    if [[ -s "${ROOT_DIR}/${asset}" ]]; then
        ok "Asset present: ${asset}"
    else
        fail "Missing or empty asset: ${asset}"
    fi
done

echo "[6/8] Checking anti-Snap pin & package lists..."
if grep -q "Pin-Priority: -10" "${ROOT_DIR}/config/apt/nosnap.pref"; then
    ok "Anti-Snap APT pin configured"
else
    fail "Anti-Snap APT pin missing"
fi
for plist in base desktop-gnome apps ai-voice installer; do
    count=$(grep -Evc '^\s*(#|$)' "${ROOT_DIR}/config/packages/${plist}.list")
    if [[ "${count}" -gt 0 ]]; then
        ok "Package list ${plist}.list (${count} packages)"
    else
        fail "Package list ${plist}.list is empty"
    fi
done

echo "[7/8] Checking .desktop files..."
for dfile in "${ROOT_DIR}"/branding/gnome/*.desktop; do
    if grep -q '^\[Desktop Entry\]' "${dfile}" && grep -q '^Exec=' "${dfile}" && grep -q '^Name=' "${dfile}"; then
        ok "Desktop entry valid: ${dfile#"${ROOT_DIR}"/}"
    else
        fail "Invalid desktop entry: ${dfile#"${ROOT_DIR}"/}"
    fi
done

echo "[8/8] Running Gaza AI unit & integration tests..."
if "${PY_BIN}" -m unittest discover -s "${ROOT_DIR}/tests" -v; then
    ok "Gaza AI test suite passed"
else
    fail "Gaza AI test suite failed"
fi

echo ""
echo "Validation summary: ${PASS} passed, ${FAIL} failed."
if [[ "${FAIL}" -ne 0 ]]; then
    exit 1
fi
