"""Pure-Python multi-resolution icon generator for WinTools 4-in-1 Setup."""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path


def _png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def _encode_png(width: int, height: int, rgba: bytearray) -> bytes:
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", idat)
        + _png_chunk(b"IEND", b"")
    )


def _blend(rgba: bytearray, w: int, x: int, y: int, r: int, g: int, b: int, a: float) -> None:
    if a <= 0.0:
        return
    if a > 1.0:
        a = 1.0
    idx = (y * w + x) * 4
    inv = 1.0 - a
    rgba[idx] = int(r * a + rgba[idx] * inv)
    rgba[idx + 1] = int(g * a + rgba[idx + 1] * inv)
    rgba[idx + 2] = int(b * a + rgba[idx + 2] * inv)
    out_a = a + (rgba[idx + 3] / 255.0) * inv
    rgba[idx + 3] = int(min(255, max(0, out_a * 255)))


def _inside_rrect(px: float, py: float, x0: float, y0: float, x1: float, y1: float, rad: float) -> bool:
    if px < x0 or px > x1 or py < y0 or py > y1:
        return False
    cx = min(max(px, x0 + rad), x1 - rad)
    cy = min(max(py, y0 + rad), y1 - rad)
    dx = px - cx
    dy = py - cy
    return (dx * dx + dy * dy) <= rad * rad


def _draw_icon(size: int) -> bytes:
    rgba = bytearray(size * size * 4)
    samples = ((0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75))

    m = size * 0.04
    rad = size * 0.22
    border = max(1.0, size * 0.03)

    # Outer dark slate card with subtle blue-violet gradient + rim
    for y in range(size):
        for x in range(size):
            hit_out = 0
            hit_in = 0
            for sx, sy in samples:
                px, py = x + sx, y + sy
                if _inside_rrect(px, py, m, m, size - m, size - m, rad):
                    hit_out += 1
                if _inside_rrect(px, py, m + border, m + border, size - m - border, size - m - border, max(1.0, rad - border)):
                    hit_in += 1
            if hit_out:
                t = (x + y) / (2.0 * size)
                if hit_in < hit_out:
                    # Subtle gradient border
                    br = int(56 * (1 - t) + 139 * t)
                    bg = int(189 * (1 - t) + 92 * t)
                    bb = int(248 * (1 - t) + 246 * t)
                    _blend(rgba, size, x, y, br, bg, bb, (hit_out - hit_in) / 4.0)
                if hit_in:
                    r = int(15 * (1 - t) + 24 * t)
                    g = int(23 * (1 - t) + 33 * t)
                    b = int(42 * (1 - t) + 64 * t)
                    _blend(rgba, size, x, y, r, g, b, hit_in / 4.0)

    # 2x2 colored tiles representing the 4 tools
    # Top-left: rust-cmd (amber/orange), Top-right: rust-ps (sky blue),
    # Bottom-left: fastlaunch (emerald), Bottom-right: pc-tidy (violet)
    tiles = [
        (0.18, 0.18, 0.46, 0.46, (249, 115, 22), (245, 158, 11)),   # rust-cmd
        (0.54, 0.18, 0.82, 0.46, (14, 165, 233), (56, 189, 248)),   # rust-ps
        (0.18, 0.54, 0.46, 0.82, (16, 185, 129), (52, 211, 153)),   # fastlaunch
        (0.54, 0.54, 0.82, 0.82, (124, 58, 237), (167, 139, 250)),  # pc-tidy
    ]
    tr = size * 0.075
    for x0f, y0f, x1f, y1f, c1, c2 in tiles:
        x0, y0, x1, y1 = x0f * size, y0f * size, x1f * size, y1f * size
        for y in range(max(0, int(y0) - 1), min(size, int(y1) + 2)):
            for x in range(max(0, int(x0) - 1), min(size, int(x1) + 2)):
                hit = 0
                for sx, sy in samples:
                    if _inside_rrect(x + sx, y + sy, x0, y0, x1, y1, tr):
                        hit += 1
                if hit:
                    t = ((x - x0) + (y - y0)) / max(1.0, (x1 - x0) + (y1 - y0))
                    t = min(1.0, max(0.0, t))
                    r = int(c1[0] * (1 - t) + c2[0] * t)
                    g = int(c1[1] * (1 - t) + c2[1] * t)
                    b = int(c1[2] * (1 - t) + c2[2] * t)
                    _blend(rgba, size, x, y, r, g, b, hit / 4.0)

    # Center circular badge with downward install arrow
    cx, cy = size * 0.50, size * 0.50
    badge_r = size * 0.175
    ring_r = size * 0.205
    for y in range(max(0, int(cy - ring_r) - 2), min(size, int(cy + ring_r) + 2)):
        for x in range(max(0, int(cx - ring_r) - 2), min(size, int(cx + ring_r) + 2)):
            hit_ring = 0
            hit_badge = 0
            for sx, sy in samples:
                dx = (x + sx) - cx
                dy = (y + sy) - cy
                d2 = dx * dx + dy * dy
                if d2 <= ring_r * ring_r:
                    hit_ring += 1
                if d2 <= badge_r * badge_r:
                    hit_badge += 1
            if hit_ring:
                _blend(rgba, size, x, y, 15, 23, 42, hit_ring / 4.0)
            if hit_badge:
                _blend(rgba, size, x, y, 248, 250, 252, hit_badge / 4.0)

    # Downward arrow inside the center badge
    shaft_w = size * 0.055
    shaft_top = cy - size * 0.095
    shaft_bot = cy + size * 0.025
    head_top = cy + size * 0.005
    head_bot = cy + size * 0.105
    head_half = size * 0.095

    for y in range(max(0, int(shaft_top) - 1), min(size, int(head_bot) + 2)):
        for x in range(max(0, int(cx - head_half) - 1), min(size, int(cx + head_half) + 2)):
            hit = 0
            for sx, sy in samples:
                px, py = x + sx, y + sy
                in_shaft = (abs(px - cx) <= shaft_w * 0.5) and (shaft_top <= py <= shaft_bot)
                in_head = False
                if head_top <= py <= head_bot:
                    frac = (py - head_top) / max(1e-6, head_bot - head_top)
                    if abs(px - cx) <= head_half * (1.0 - frac):
                        in_head = True
                if in_shaft or in_head:
                    hit += 1
            if hit:
                _blend(rgba, size, x, y, 15, 23, 42, hit / 4.0)

    return _encode_png(size, size, rgba)


def build_ico(out_path: Path) -> None:
    sizes = (256, 64, 48, 32, 16)
    frames = [(s, _draw_icon(s)) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(frames))
    entries = bytearray()
    payload = bytearray()
    offset = 6 + 16 * len(frames)

    for s, png in frames:
        w = 0 if s >= 256 else s
        h = 0 if s >= 256 else s
        entries.extend(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(png), offset))
        payload.extend(png)
        offset += len(png)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(header + bytes(entries) + bytes(payload))


if __name__ == "__main__":
    target = Path(__file__).resolve().parent / "assets" / "installer.ico"
    build_ico(target)
    print(f"Icon saved: {target} ({target.stat().st_size} bytes)")
