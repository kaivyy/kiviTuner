#!/usr/bin/env python3
"""Deterministically generates branded desktop installer assets for kiviTuner.

Produces:
- src-tauri/windows/sidebar.bmp (164x314, 24-bit BMP for NSIS welcome/finish pages)
- src-tauri/windows/header.bmp  (150x57,  24-bit BMP for NSIS interior header)
- src-tauri/macos/dmg-background.png (660x400, RGBA PNG for macOS DMG window)
- src-tauri/linux/wizard-banner.svg & .png (640x96 banner for Linux GUI setup)
"""

from __future__ import annotations

import pathlib
import cairo
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parents[2]
WIN_DIR = ROOT / "src-tauri" / "windows"
MAC_DIR = ROOT / "src-tauri" / "macos"
LIN_DIR = ROOT / "src-tauri" / "linux"


def hex_rgb(value: str) -> tuple[float, float, float]:
    h = value.lstrip("#")
    return (int(h[0:2], 16) / 255.0, int(h[2:4], 16) / 255.0, int(h[4:6], 16) / 255.0)


def draw_poly(ctx: cairo.Context, pts: list[tuple[float, float]], color: str, scale: float = 1.0, ox: float = 0.0, oy: float = 0.0) -> None:
    ctx.set_source_rgb(*hex_rgb(color))
    ctx.move_to(ox + pts[0][0] * scale, oy + pts[0][1] * scale)
    for x, y in pts[1:]:
        ctx.line_to(ox + x * scale, oy + y * scale)
    ctx.close_path()
    ctx.fill()


def draw_rounded_rect(ctx: cairo.Context, x: float, y: float, w: float, h: float, r: float) -> None:
    import math
    ctx.new_sub_path()
    ctx.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    ctx.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    ctx.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    ctx.arc(x + r, y + r, r, math.pi, 3 * math.pi / 2)
    ctx.close_path()


def draw_kt_badge(ctx: cairo.Context, x: float, y: float, size: float) -> None:
    s = size / 1024.0
    ctx.save()
    draw_rounded_rect(ctx, x + 64 * s, y + 64 * s, 896 * s, 896 * s, 196 * s)
    ctx.clip_preserve()
    ctx.set_source_rgb(*hex_rgb("#0A0D12"))
    ctx.fill()

    draw_poly(ctx, [(64, 760), (792, 64), (960, 64), (960, 960), (64, 960)], "#131A26", s, x, y)
    draw_poly(ctx, [(64, 252), (252, 64), (64, 64)], "#182030", s, x, y)
    ctx.reset_clip()

    draw_rounded_rect(ctx, x + 71 * s, y + 71 * s, 882 * s, 882 * s, 189 * s)
    ctx.set_source_rgb(*hex_rgb("#243044"))
    ctx.set_line_width(max(1.2, 14 * s))
    ctx.stroke()

    # K monogram
    draw_poly(ctx, [(266, 268), (360, 268), (264, 748), (170, 748)], "#F1F5F9", s, x, y)
    draw_poly(ctx, [(314, 484), (444, 268), (550, 268), (368, 538)], "#F1F5F9", s, x, y)
    draw_poly(ctx, [(316, 496), (382, 456), (492, 748), (388, 748)], "#F1F5F9", s, x, y)

    # T monogram + redline
    draw_poly(ctx, [(588, 268), (774, 268), (756, 356), (570, 356)], "#38BDF8", s, x, y)
    draw_poly(ctx, [(792, 268), (858, 268), (840, 356), (774, 356)], "#EF4444", s, x, y)
    draw_poly(ctx, [(628, 342), (724, 342), (643, 748), (547, 748)], "#38BDF8", s, x, y)

    # Baseline calibration ticks
    draw_poly(ctx, [(164, 790), (648, 790), (645, 806), (161, 806)], "#243044", s, x, y)
    draw_poly(ctx, [(666, 790), (756, 790), (753, 806), (663, 806)], "#38BDF8", s, x, y)
    draw_poly(ctx, [(774, 790), (822, 790), (819, 806), (771, 806)], "#EF4444", s, x, y)
    ctx.restore()


def cairo_surface_to_pil(surface: cairo.ImageSurface) -> Image.Image:
    surface.flush()
    w, h = surface.get_width(), surface.get_height()
    return Image.frombuffer("RGBA", (w, h), surface.get_data(), "raw", "BGRA", 0, 1).copy()


def build_nsis_sidebar() -> None:
    w, h = 164, 314
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    ctx = cairo.Context(surf)

    ctx.set_source_rgb(*hex_rgb("#0A0D12"))
    ctx.paint()
    draw_poly(ctx, [(0, 220), (w, 96), (w, h), (0, h)], "#111824")
    ctx.set_source_rgb(*hex_rgb("#1E293B"))
    ctx.set_line_width(1.0)
    ctx.move_to(0, 220)
    ctx.line_to(w, 96)
    ctx.stroke()

    # Right vertical accent rail
    ctx.set_source_rgb(*hex_rgb("#38BDF8"))
    ctx.rectangle(w - 3, 0, 3, h)
    ctx.fill()

    draw_kt_badge(ctx, 32, 34, 100)

    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    ctx.set_font_size(15)
    ctx.set_source_rgb(*hex_rgb("#F1F5F9"))
    ctx.move_to(22, 166)
    ctx.show_text("kiviTuner")

    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(9.5)
    ctx.set_source_rgb(*hex_rgb("#94A3B8"))
    ctx.move_to(22, 184)
    ctx.show_text("ECU Calibration &")
    ctx.move_to(22, 197)
    ctx.show_text("Reverse Engineering")

    # Technical calibration bar
    ctx.set_source_rgb(*hex_rgb("#243044"))
    ctx.rectangle(22, 268, 78, 3)
    ctx.fill()
    ctx.set_source_rgb(*hex_rgb("#38BDF8"))
    ctx.rectangle(104, 268, 22, 3)
    ctx.fill()
    ctx.set_source_rgb(*hex_rgb("#EF4444"))
    ctx.rectangle(130, 268, 12, 3)
    ctx.fill()

    ctx.set_font_size(8.5)
    ctx.set_source_rgb(*hex_rgb("#64748B"))
    ctx.move_to(22, 288)
    ctx.show_text("Desktop Setup")

    img = cairo_surface_to_pil(surf).convert("RGB")
    img.save(WIN_DIR / "sidebar.bmp", format="BMP")


def build_nsis_header() -> None:
    w, h = 150, 57
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    ctx = cairo.Context(surf)

    ctx.set_source_rgb(*hex_rgb("#0A0D12"))
    ctx.paint()
    draw_poly(ctx, [(52, h), (112, 0), (w, 0), (w, h)], "#131A26")

    ctx.set_source_rgb(*hex_rgb("#38BDF8"))
    ctx.rectangle(0, h - 2, w, 2)
    ctx.fill()

    draw_kt_badge(ctx, 100, 6, 44)
    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    ctx.set_font_size(12.5)
    ctx.set_source_rgb(*hex_rgb("#F1F5F9"))
    ctx.move_to(14, 26)
    ctx.show_text("kiviTuner")

    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(8.5)
    ctx.set_source_rgb(*hex_rgb("#94A3B8"))
    ctx.move_to(14, 41)
    ctx.show_text("Setup Wizard")

    img = cairo_surface_to_pil(surf).convert("RGB")
    img.save(WIN_DIR / "header.bmp", format="BMP")


def build_macos_dmg_bg() -> None:
    w, h = 660, 400
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    ctx = cairo.Context(surf)

    ctx.set_source_rgb(*hex_rgb("#0A0D12"))
    ctx.paint()
    draw_poly(ctx, [(0, 320), (460, 0), (w, 0), (w, h), (0, h)], "#111824")

    # Subtle rounded card behind icon drop slots
    draw_rounded_rect(ctx, 68, 92, 524, 218, 22)
    ctx.set_source_rgba(*hex_rgb("#131A26"), 0.88)
    ctx.fill_preserve()
    ctx.set_source_rgb(*hex_rgb("#243044"))
    ctx.set_line_width(1.5)
    ctx.stroke()

    # Top-left wordmark
    draw_kt_badge(ctx, 28, 22, 34)
    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    ctx.set_font_size(15)
    ctx.set_source_rgb(*hex_rgb("#F1F5F9"))
    ctx.move_to(72, 43)
    ctx.show_text("kiviTuner")

    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(11)
    ctx.set_source_rgb(*hex_rgb("#94A3B8"))
    ctx.move_to(156, 43)
    ctx.show_text("macOS Application Bundle")

    # Directional arrow from x=180 to x=480 centered at y=195
    ctx.set_source_rgb(*hex_rgb("#38BDF8"))
    ctx.set_line_width(3.0)
    ctx.move_to(272, 195)
    ctx.line_to(382, 195)
    ctx.stroke()
    ctx.move_to(372, 184)
    ctx.line_to(390, 195)
    ctx.line_to(372, 206)
    ctx.close_path()
    ctx.fill()

    ctx.set_font_size(12)
    ctx.set_source_rgb(*hex_rgb("#CBD5E1"))
    text = "Drag kiviTuner into Applications to install or update in place"
    ext = ctx.text_extents(text)
    ctx.move_to((w - ext.width) / 2.0, 346)
    ctx.show_text(text)

    ctx.set_font_size(10)
    ctx.set_source_rgb(*hex_rgb("#64748B"))
    note = "Existing rulepacks, preferences, and ECU project files are preserved"
    ext2 = ctx.text_extents(note)
    ctx.move_to((w - ext2.width) / 2.0, 366)
    ctx.show_text(note)

    cairo_surface_to_pil(surf).save(MAC_DIR / "dmg-background.png", format="PNG")


def build_linux_banner() -> None:
    w, h = 640, 92
    svg = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 92" fill="none">
  <rect width="640" height="92" rx="16" fill="#0A0D12"/>
  <path d="M180 92 L290 0 H640 V92 Z" fill="#131A26"/>
  <line x1="180" y1="92" x2="290" y2="0" stroke="#1E293B" stroke-width="1.5"/>
  <rect x="0.75" y="0.75" width="638.5" height="90.5" rx="15.25" stroke="#243044" stroke-width="1.5"/>
  <rect x="24" y="18" width="56" height="56" rx="12" fill="#0A0D12" stroke="#243044" stroke-width="1.5"/>
  <polygon points="36,30 42,30 36,60 30,60" fill="#F1F5F9"/>
  <polygon points="39,43 47,30 53,30 42,46" fill="#F1F5F9"/>
  <polygon points="39,44 43,42 50,60 44,60" fill="#F1F5F9"/>
  <polygon points="56,30 68,30 67,35 55,35" fill="#38BDF8"/>
  <polygon points="69,30 73,30 72,35 68,35" fill="#EF4444"/>
  <polygon points="59,34 65,34 60,60 54,60" fill="#38BDF8"/>
  <text x="96" y="42" fill="#F1F5F9" font-family="Google Sans, Sans" font-size="20" font-weight="700">kiviTuner Setup</text>
  <text x="96" y="62" fill="#94A3B8" font-family="Google Sans, Sans" font-size="12">Cross-Platform ECU Calibration &amp; Diagnostics Studio</text>
  <rect x="520" y="76" width="64" height="3" rx="1.5" fill="#243044"/>
  <rect x="588" y="76" width="18" height="3" rx="1.5" fill="#38BDF8"/>
  <rect x="610" y="76" width="10" height="3" rx="1.5" fill="#EF4444"/>
</svg>
"""
    (LIN_DIR / "wizard-banner.svg").write_text(svg, encoding="utf-8")

    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    ctx = cairo.Context(surf)
    draw_rounded_rect(ctx, 0, 0, w, h, 16)
    ctx.clip_preserve()
    ctx.set_source_rgb(*hex_rgb("#0A0D12"))
    ctx.fill()
    draw_poly(ctx, [(180, h), (290, 0), (w, 0), (w, h)], "#131A26")
    ctx.reset_clip()
    draw_rounded_rect(ctx, 0.75, 0.75, w - 1.5, h - 1.5, 15.25)
    ctx.set_source_rgb(*hex_rgb("#243044"))
    ctx.set_line_width(1.5)
    ctx.stroke()

    draw_kt_badge(ctx, 20, 14, 64)
    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    ctx.set_font_size(20)
    ctx.set_source_rgb(*hex_rgb("#F1F5F9"))
    ctx.move_to(98, 43)
    ctx.show_text("kiviTuner Setup")
    ctx.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(12)
    ctx.set_source_rgb(*hex_rgb("#94A3B8"))
    ctx.move_to(98, 63)
    ctx.show_text("ECU Calibration & Diagnostics Studio")
    cairo_surface_to_pil(surf).save(LIN_DIR / "wizard-banner.png", format="PNG")


def main() -> None:
    for d in (WIN_DIR, MAC_DIR, LIN_DIR):
        d.mkdir(parents=True, exist_ok=True)
    build_nsis_sidebar()
    build_nsis_header()
    build_macos_dmg_bg()
    build_linux_banner()
    print("Generated installer assets cleanly.")


if __name__ == "__main__":
    main()
