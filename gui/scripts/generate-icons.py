#!/usr/bin/env python3
"""Generate deterministic, offline Vanguard PWA icons & favicon using Python stdlib only."""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PUBLIC_DIR = ROOT / "web" / "public"
ICONS_DIR = PUBLIC_DIR / "icons"

# Dark-first Vanguard palette (from gui/UI_DESIGN.md)
BG_APP = (0x16, 0x15, 0x12, 0xFF)
BG_SURFACE = (0x22, 0x20, 0x1D, 0xFF)
BORDER = (0x3A, 0x36, 0x31, 0xFF)
ACCENT = (0x4F, 0x8F, 0x5B, 0xFF)
ACCENT_LIGHT = (0x5F, 0xA6, 0x6C, 0xFF)
IVORY = (0xEC, 0xE9, 0xE4, 0xFF)
TRANSPARENT = (0x00, 0x00, 0x00, 0x00)


def _clamp01(v: float) -> float:
    return 0.0 if v < 0.0 else (1.0 if v > 1.0 else v)


def _blend(dst: tuple[int, int, int, int], src: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    sa = src[3] / 255.0
    da = dst[3] / 255.0
    oa = sa + da * (1.0 - sa)
    if oa <= 0.0:
        return TRANSPARENT
    r = (src[0] * sa + dst[0] * da * (1.0 - sa)) / oa
    g = (src[1] * sa + dst[1] * da * (1.0 - sa)) / oa
    b = (src[2] * sa + dst[2] * da * (1.0 - sa)) / oa
    return (round(r), round(g), round(b), round(oa * 255.0))


def _inside_round_rect(x: float, y: float, x0: float, y0: float, x1: float, y1: float, r: float) -> bool:
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    dx = x - cx
    dy = y - cy
    return (dx * dx + dy * dy) <= (r * r)


def _inside_diamond(x: float, y: float, cx: float, cy: float, rx: float, ry: float) -> bool:
    return (abs(x - cx) / rx + abs(y - cy) / ry) <= 1.0


def _sample_icon(u: float, v: float, maskable: bool) -> tuple[int, int, int, int]:
    """Sample normalized coordinates (u, v) in [0, 1] x [0, 1]."""
    color = BG_APP if maskable else TRANSPARENT

    # Outer badge (for 'any' icons, rounded square with subtle border).
    if not maskable:
        if _inside_round_rect(u, v, 0.02, 0.02, 0.98, 0.98, 0.21):
            color = BORDER
        if _inside_round_rect(u, v, 0.04, 0.04, 0.96, 0.96, 0.19):
            color = BG_APP

    # Board frame scale: maskable keeps emblem comfortably inside inner ~62% safe zone.
    half = 0.27 if maskable else 0.34
    frame_pad = 0.025 if maskable else 0.03
    cx, cy = 0.5, 0.5
    bx0, by0 = cx - half, cy - half
    bx1, by1 = cx + half, cy + half

    # Subtle elevated surface frame + border around the 2x2 checkered mark.
    if _inside_round_rect(u, v, bx0 - frame_pad, by0 - frame_pad, bx1 + frame_pad, by1 + frame_pad, 0.055 if maskable else 0.07):
        color = _blend(color, BORDER)
    if _inside_round_rect(u, v, bx0 - frame_pad * 0.5, by0 - frame_pad * 0.5, bx1 + frame_pad * 0.5, by1 + frame_pad * 0.5, 0.045 if maskable else 0.055):
        color = _blend(color, BG_SURFACE)

    # 2x2 checkered Vanguard board mark clipped to rounded inner rect.
    if _inside_round_rect(u, v, bx0, by0, bx1, by1, 0.035 if maskable else 0.045):
        right = u >= cx
        bottom = v >= cy
        is_accent = right != bottom
        if is_accent:
            # Subtle vertical sheen on green squares
            t = _clamp01((v - by0) / (by1 - by0))
            sq_col = (
                round(ACCENT_LIGHT[0] * (1.0 - t) + ACCENT[0] * t),
                round(ACCENT_LIGHT[1] * (1.0 - t) + ACCENT[1] * t),
                round(ACCENT_LIGHT[2] * (1.0 - t) + ACCENT[2] * t),
                0xFF,
            )
            color = sq_col
        else:
            color = IVORY

        # Crisp center geometric crest (dark diamond ring + ivory dot) evoking a chess piece / vanguard chevron.
        outer_r = half * 0.42
        mid_r = half * 0.28
        inner_r = half * 0.12
        if _inside_diamond(u, v, cx, cy, outer_r, outer_r):
            color = BG_APP
        if _inside_diamond(u, v, cx, cy, mid_r, mid_r):
            color = ACCENT_LIGHT
        if math.hypot(u - cx, v - cy) <= inner_r:
            color = IVORY

    return color


def render_png(size: int, maskable: bool, out_path: Path, samples: int = 4) -> None:
    """Render an anti-aliased RGBA PNG using pure Python stdlib."""
    raw = bytearray()
    inv_n = 1.0 / (samples * samples)
    for y in range(size):
        raw.append(0)  # PNG filter type 0 (None)
        for x in range(size):
            ar = ag = ab = aa = 0.0
            for sy in range(samples):
                v = (y + (sy + 0.5) / samples) / size
                for sx in range(samples):
                    u = (x + (sx + 0.5) / samples) / size
                    r, g, b, a = _sample_icon(u, v, maskable)
                    # Premultiplied accumulation for clean alpha AA.
                    af = a / 255.0
                    ar += r * af
                    ag += g * af
                    ab += b * af
                    aa += af
            aa *= inv_n
            if aa <= 0.0:
                raw.extend((0, 0, 0, 0))
            else:
                pr = int(min(255, round((ar * inv_n) / aa)))
                pg = int(min(255, round((ag * inv_n) / aa)))
                pb = int(min(255, round((ab * inv_n) / aa)))
                pa = int(min(255, round(aa * 255.0)))
                raw.extend((pr, pg, pb, pa))

    def chunk(ctype: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(ctype + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + ctype + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)  # 8-bit RGBA
    idat = zlib.compress(bytes(raw), level=9)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(png)


def write_favicon_svg(out_path: Path) -> None:
    svg = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
  <rect x="2" y="2" width="60" height="60" rx="13" fill="#161512" stroke="#3a3631" stroke-width="2"/>
  <rect x="10" y="10" width="44" height="44" rx="5" fill="#22201d" stroke="#3a3631" stroke-width="1.5"/>
  <clipPath id="board-clip">
    <rect x="12" y="12" width="40" height="40" rx="3.5"/>
  </clipPath>
  <g clip-path="url(#board-clip)">
    <rect x="12" y="12" width="20" height="20" fill="#ece9e4"/>
    <rect x="32" y="12" width="20" height="20" fill="#4f8f5b"/>
    <rect x="12" y="32" width="20" height="20" fill="#4f8f5b"/>
    <rect x="32" y="32" width="20" height="20" fill="#ece9e4"/>
    <polygon points="32,22 42,32 32,42 22,32" fill="#161512"/>
    <polygon points="32,25.5 38.5,32 32,38.5 25.5,32" fill="#5fa66c"/>
    <circle cx="32" cy="32" r="2.8" fill="#ece9e4"/>
  </g>
</svg>
"""
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(svg, encoding="utf-8")


def main() -> None:
    write_favicon_svg(PUBLIC_DIR / "favicon.svg")
    render_png(192, maskable=False, out_path=ICONS_DIR / "icon-192.png")
    render_png(512, maskable=False, out_path=ICONS_DIR / "icon-512.png")
    render_png(192, maskable=True, out_path=ICONS_DIR / "icon-maskable-192.png")
    render_png(512, maskable=True, out_path=ICONS_DIR / "icon-maskable-512.png")
    render_png(180, maskable=True, out_path=ICONS_DIR / "apple-touch-icon.png")
    print(f"Generated favicon.svg and 5 PNG icons under {PUBLIC_DIR}")


if __name__ == "__main__":
    main()
