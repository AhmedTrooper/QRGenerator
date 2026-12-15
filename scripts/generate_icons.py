#!/usr/bin/env python3
"""Generate crisp, supersampled QRGenerator app icons for Linux, Windows, and macOS."""

from __future__ import annotations

from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "desktop" / "assets" / "icons"


def lerp(a: int, b: int, t: float) -> int:
    return int(round(a + (b - a) * t))


def render_master(size: int = 4096) -> Image.Image:
    """Render a 4096x4096 RGBA master icon for crisp downsampling."""
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))

    # Build vertical Zinc-900 (#18181B) -> Zinc-950 (#09090B) rounded squircle mask.
    margin = int(size * 0.055)
    box = (margin, margin, size - margin, size - margin)
    radius = int(size * 0.225)

    mask = Image.new("L", (size, size), 0)
    mask_draw = ImageDraw.Draw(mask)
    mask_draw.rounded_rectangle(box, radius=radius, fill=255)

    grad = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    grad_draw = ImageDraw.Draw(grad)
    top = (28, 28, 34)
    bottom = (9, 9, 11)
    for y in range(margin, size - margin):
        t = (y - margin) / max(1, (size - 2 * margin))
        r = lerp(top[0], bottom[0], t)
        g = lerp(top[1], bottom[1], t)
        b = lerp(top[2], bottom[2], t)
        grad_draw.line([(margin, y), (size - margin, y)], fill=(r, g, b, 255))

    img.paste(grad, (0, 0), mask)
    draw = ImageDraw.Draw(img)

    # Subtle shadcn-zinc outer hairline border + inner rim glow.
    stroke = max(4, int(size * 0.011))
    draw.rounded_rectangle(box, radius=radius, outline=(63, 63, 70, 235), width=stroke)

    # Subtle cyan radial glow behind bottom-right accent modules.
    inner_margin = int(size * 0.195)
    grid_area = size - 2 * inner_margin
    cell = grid_area / 9.0

    def draw_finder(gx: int, gy: int, accent_center: bool = False) -> None:
        ox = inner_margin + gx * cell
        oy = inner_margin + gy * cell
        outer_sz = 3.2 * cell
        mid_pad = 0.58 * cell
        inner_pad = 1.12 * cell
        draw.rounded_rectangle(
            (ox, oy, ox + outer_sz, oy + outer_sz),
            radius=int(cell * 0.55),
            fill=(250, 250, 250, 255),
        )
        draw.rounded_rectangle(
            (ox + mid_pad, oy + mid_pad, ox + outer_sz - mid_pad, oy + outer_sz - mid_pad),
            radius=int(cell * 0.30),
            fill=(15, 15, 19, 255),
        )
        core_color = (56, 189, 248, 255) if accent_center else (250, 250, 250, 255)
        draw.rounded_rectangle(
            (ox + inner_pad, oy + inner_pad, ox + outer_sz - inner_pad, oy + outer_sz - inner_pad),
            radius=int(cell * 0.22),
            fill=core_color,
        )

    # Three iconic QR finder blocks: top-left, top-right, bottom-left.
    draw_finder(0, 0)
    draw_finder(5.8, 0)
    draw_finder(0, 5.8)

    # Center timing dot + bottom-right sky-cyan Axum streaming bridge motif.
    def draw_module(gx: float, gy: float, w: float = 1.0, h: float = 1.0, color=(250, 250, 250, 255)) -> None:
        x0 = inner_margin + gx * cell
        y0 = inner_margin + gy * cell
        x1 = x0 + w * cell
        y1 = y0 + h * cell
        draw.rounded_rectangle((x0, y0, x1, y1), radius=int(cell * 0.24), fill=color)

    sky = (56, 189, 248, 255)
    sky_dim = (34, 211, 238, 255)
    white = (244, 244, 245, 255)
    muted = (161, 161, 170, 255)

    # Timing / alignment bridge dots
    draw_module(4.0, 0.4, 0.9, 0.9, muted)
    draw_module(4.0, 2.0, 0.9, 0.9, white)
    draw_module(0.4, 4.0, 0.9, 0.9, muted)
    draw_module(2.0, 4.0, 0.9, 0.9, white)
    draw_module(4.0, 4.0, 1.0, 1.0, sky)

    # Bottom-right data / stream cluster
    draw_module(5.8, 4.1, 1.0, 1.0, white)
    draw_module(7.8, 4.1, 1.2, 1.0, sky)
    draw_module(4.1, 5.8, 1.0, 1.0, white)
    draw_module(5.8, 5.8, 1.35, 1.35, sky)
    draw_module(7.8, 5.8, 1.2, 1.2, white)
    draw_module(5.8, 7.8, 1.2, 1.2, white)
    draw_module(7.65, 7.65, 1.35, 1.35, sky_dim)

    return img


def write_svg(path: Path) -> None:
    svg = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" fill="none">
  <defs>
    <linearGradient id="bg" x1="512" y1="56" x2="512" y2="968" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#1C1C22"/>
      <stop offset="100%" stop-color="#09090B"/>
    </linearGradient>
  </defs>
  <rect x="56" y="56" width="912" height="912" rx="230" fill="url(#bg)" stroke="#3F3F46" stroke-width="12"/>
  <!-- Top-left finder -->
  <rect x="200" y="200" width="222" height="222" rx="38" fill="#FAFAFA"/>
  <rect x="240" y="240" width="142" height="142" rx="20" fill="#0F0F13"/>
  <rect x="278" y="278" width="66" height="66" rx="14" fill="#FAFAFA"/>
  <!-- Top-right finder -->
  <rect x="602" y="200" width="222" height="222" rx="38" fill="#FAFAFA"/>
  <rect x="642" y="240" width="142" height="142" rx="20" fill="#0F0F13"/>
  <rect x="680" y="278" width="66" height="66" rx="14" fill="#FAFAFA"/>
  <!-- Bottom-left finder -->
  <rect x="200" y="602" width="222" height="222" rx="38" fill="#FAFAFA"/>
  <rect x="240" y="642" width="142" height="142" rx="20" fill="#0F0F13"/>
  <rect x="278" y="680" width="66" height="66" rx="14" fill="#FAFAFA"/>
  <!-- Timing & stream accent modules -->
  <rect x="478" y="228" width="62" height="62" rx="16" fill="#A1A1AA"/>
  <rect x="478" y="339" width="62" height="62" rx="16" fill="#FAFAFA"/>
  <rect x="228" y="478" width="62" height="62" rx="16" fill="#A1A1AA"/>
  <rect x="339" y="478" width="62" height="62" rx="16" fill="#FAFAFA"/>
  <rect x="478" y="478" width="69" height="69" rx="17" fill="#38BDF8"/>
  <rect x="602" y="485" width="69" height="69" rx="17" fill="#FAFAFA"/>
  <rect x="741" y="485" width="83" height="69" rx="17" fill="#38BDF8"/>
  <rect x="485" y="602" width="69" height="69" rx="17" fill="#FAFAFA"/>
  <rect x="602" y="602" width="94" height="94" rx="20" fill="#38BDF8"/>
  <rect x="741" y="602" width="83" height="83" rx="19" fill="#FAFAFA"/>
  <rect x="602" y="741" width="83" height="83" rx="19" fill="#FAFAFA"/>
  <rect x="730" y="730" width="94" height="94" rx="20" fill="#22D3EE"/>
</svg>
"""
    path.write_text(svg, encoding="utf-8")


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    master = render_master(4096)

    for filename, px_size in [
        ("qrgenerator-1024.png", 1024),
        ("qrgenerator.png", 512),
        ("qrgenerator-256.png", 256),
    ]:
        resized = master.resize((px_size, px_size), Image.Resampling.LANCZOS)
        resized.save(OUT_DIR / filename, format="PNG", optimize=True)

    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_master = master.resize((256, 256), Image.Resampling.LANCZOS)
    ico_master.save(OUT_DIR / "qrgenerator.ico", format="ICO", sizes=ico_sizes)

    write_svg(OUT_DIR / "qrgenerator.svg")
    print(f"Generated icons in {OUT_DIR}")


if __name__ == "__main__":
    main()
