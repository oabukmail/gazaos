#!/usr/bin/env python3
"""Generate PNG branding assets for Plymouth, GRUB2, and Calamares from GazaOS artwork."""

import os
import shutil
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BRANDING = ROOT / "branding"
PLYMOUTH_DIR = BRANDING / "plymouth" / "gazaos"
GRUB_DIR = BRANDING / "grub" / "gazaos"
CALAMARES_BRANDING = ROOT / "calamares" / "branding" / "gazaos"


def render_svg_or_fallback(svg_path: Path, png_path: Path, width: int, height: int) -> None:
    """Render an SVG to PNG via rsvg-convert if present, otherwise synthesize a crisp Pillow graphic."""
    png_path.parent.mkdir(parents=True, exist_ok=True)
    rsvg = shutil.which("rsvg-convert")
    if rsvg:
        subprocess.run(
            [rsvg, "-w", str(width), "-h", str(height), str(svg_path), "-o", str(png_path)],
            check=True,
        )
        return

    # Pure-Python Pillow vector-style emblem fallback (matches gazaos-logo.svg palette)
    img = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    if width > height * 2:
        # Horizontal wordmark banner for Plymouth / Calamares
        icon_size = int(height * 0.78)
        icon_y = (height - icon_size) // 2
        icon_x = int(width * 0.04)
        _draw_emblem(draw, icon_x, icon_y, icon_size)

        text_x = icon_x + icon_size + int(height * 0.22)
        try:
            font_big = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", int(height * 0.42))
            font_sub = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", int(height * 0.13))
        except OSError:
            font_big = ImageFont.load_default()
            font_sub = ImageFont.load_default()

        draw.text((text_x, int(height * 0.18)), "Gaza", fill=(248, 250, 252, 255), font=font_big)
        bbox = draw.textbbox((text_x, int(height * 0.18)), "Gaza", font=font_big)
        draw.text((bbox[2], int(height * 0.18)), "OS", fill=(52, 211, 153, 255), font=font_big)
        draw.text((text_x + 2, int(height * 0.68)), "UBUNTU 26.04 LTS EDITION", fill=(148, 163, 184, 255), font=font_sub)
    else:
        pad = max(4, width // 16)
        _draw_emblem(draw, pad, pad, min(width, height) - 2 * pad)

    img.save(png_path, "PNG")


def _draw_emblem(draw: ImageDraw.ImageDraw, x: int, y: int, size: int) -> None:
    radius = max(8, size // 4)
    draw.rounded_rectangle([x, y, x + size, y + size], radius=radius, fill=(15, 61, 46, 255), outline=(255, 255, 255, 45), width=max(1, size // 64))
    cx, cy = x + size // 2, y + int(size * 0.45)
    sun_r = int(size * 0.14)
    draw.ellipse([cx - sun_r, cy - sun_r, cx + sun_r, cy + sun_r], fill=(246, 211, 101, 255))
    arc_r = int(size * 0.28)
    stroke = max(3, size // 16)
    draw.arc([cx - arc_r, y + size // 2 - arc_r, cx + arc_r, y + size // 2 + arc_r], start=20, end=315, fill=(248, 250, 252, 255), width=stroke)
    draw.line([cx + 2, y + int(size * 0.54), cx + arc_r, y + int(size * 0.54)], fill=(248, 250, 252, 255), width=stroke)
    leaf_r = max(3, size // 15)
    draw.ellipse([cx + arc_r // 2 - leaf_r, y + int(size * 0.22) - leaf_r // 2, cx + arc_r // 2 + leaf_r, y + int(size * 0.22) + leaf_r // 2], fill=(16, 185, 129, 255))


def generate_plymouth_ui() -> None:
    PLYMOUTH_DIR.mkdir(parents=True, exist_ok=True)
    render_svg_or_fallback(BRANDING / "logo" / "gazaos-logo-light.svg", PLYMOUTH_DIR / "logo.png", 480, 120)

    # Progress bar track
    box = Image.new("RGBA", (320, 10), (0, 0, 0, 0))
    d = ImageDraw.Draw(box)
    d.rounded_rectangle([0, 0, 319, 9], radius=5, fill=(15, 41, 51, 230), outline=(52, 211, 153, 90), width=1)
    box.save(PLYMOUTH_DIR / "progress_box.png", "PNG")

    # Progress bar fill
    bar = Image.new("RGBA", (316, 6), (0, 0, 0, 0))
    d = ImageDraw.Draw(bar)
    d.rounded_rectangle([0, 0, 315, 5], radius=3, fill=(16, 185, 129, 255))
    bar.save(PLYMOUTH_DIR / "progress_bar.png", "PNG")

    # LUKS password entry box
    entry = Image.new("RGBA", (296, 30), (0, 0, 0, 0))
    d = ImageDraw.Draw(entry)
    d.rounded_rectangle([0, 0, 295, 29], radius=6, fill=(9, 22, 29, 240), outline=(52, 211, 153, 140), width=1)
    entry.save(PLYMOUTH_DIR / "entry.png", "PNG")

    # Lock icon
    lock = Image.new("RGBA", (24, 24), (0, 0, 0, 0))
    d = ImageDraw.Draw(lock)
    d.arc([6, 2, 18, 14], start=180, end=360, fill=(52, 211, 153, 255), width=2)
    d.rounded_rectangle([4, 10, 20, 22], radius=3, fill=(52, 211, 153, 255))
    lock.save(PLYMOUTH_DIR / "lock.png", "PNG")

    # Password bullet
    bullet = Image.new("RGBA", (10, 10), (0, 0, 0, 0))
    d = ImageDraw.Draw(bullet)
    d.ellipse([1, 1, 8, 8], fill=(248, 250, 252, 255))
    bullet.save(PLYMOUTH_DIR / "bullet.png", "PNG")


def generate_grub_assets() -> None:
    GRUB_DIR.mkdir(parents=True, exist_ok=True)
    night_wp = BRANDING / "wallpapers" / "gazaos-night.jpg"
    if night_wp.exists():
        img = Image.open(night_wp).convert("RGB").resize((1920, 1080), Image.Resampling.LANCZOS)
        # Slightly darken for crisp GRUB text contrast
        overlay = Image.new("RGBA", img.size, (6, 15, 20, 90))
        img = Image.alpha_composite(img.convert("RGBA"), overlay).convert("RGB")
        img.save(GRUB_DIR / "background.png", "PNG")

    # Selected menu item highlight bar (GRUB 9-slice center)
    sel = Image.new("RGBA", (16, 40), (16, 185, 129, 75))
    d = ImageDraw.Draw(sel)
    d.rectangle([0, 0, 15, 1], fill=(52, 211, 153, 180))
    d.rectangle([0, 38, 15, 39], fill=(52, 211, 153, 180))
    sel.save(GRUB_DIR / "select_c.png", "PNG")


def generate_calamares_assets() -> None:
    CALAMARES_BRANDING.mkdir(parents=True, exist_ok=True)
    render_svg_or_fallback(BRANDING / "logo" / "gazaos-logo.svg", CALAMARES_BRANDING / "logo.png", 128, 128)
    render_svg_or_fallback(BRANDING / "logo" / "gazaos-logo-light.svg", CALAMARES_BRANDING / "banner.png", 420, 105)

    day_wp = BRANDING / "wallpapers" / "gazaos-day.jpg"
    if day_wp.exists():
        img = Image.open(day_wp).convert("RGB").resize((960, 540), Image.Resampling.LANCZOS)
        img.save(CALAMARES_BRANDING / "welcome.png", "PNG")


def main() -> int:
    generate_plymouth_ui()
    generate_grub_assets()
    generate_calamares_assets()
    print("Generated all GazaOS Plymouth, GRUB2, and Calamares PNG assets.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
