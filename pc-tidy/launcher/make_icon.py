"""Генерирует иконку launcher/pc_tidy.ico на чистом Python (PNG-in-ICO)."""

from __future__ import annotations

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
    if a <= 0:
        return
    if a > 1:
        a = 1.0
    idx = (y * w + x) * 4
    inv = 1.0 - a
    rgba[idx] = int(r * a + rgba[idx] * inv)
    rgba[idx + 1] = int(g * a + rgba[idx + 1] * inv)
    rgba[idx + 2] = int(b * a + rgba[idx + 2] * inv)
    out_a = a + (rgba[idx + 3] / 255.0) * inv
    rgba[idx + 3] = int(min(255, max(0, out_a * 255)))


def _inside_rounded_rect(px: float, py: float, x0: float, y0: float, x1: float, y1: float, rad: float) -> bool:
    if px < x0 or px > x1 or py < y0 or py > y1:
        return False
    cx = min(max(px, x0 + rad), x1 - rad)
    cy = min(max(py, y0 + rad), y1 - rad)
    dx = px - cx
    dy = py - cy
    return (dx * dx + dy * dy) <= rad * rad


def _draw_icon(size: int) -> bytes:
    rgba = bytearray(size * size * 4)
    # 2x2 суперсэмплинг для гладких краёв
    samples = ((0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75))
    margin = size * 0.06
    rad = size * 0.22

    # Фон — градиент от #38bdf8 к #818cf8 в скруглённом квадрате
    for y in range(size):
        for x in range(size):
            hit = 0
            for sx, sy in samples:
                if _inside_rounded_rect(x + sx, y + sy, margin, margin, size - margin, size - margin, rad):
                    hit += 1
            if hit:
                t = ((x + y) / (2.0 * size))
                r = int(56 * (1 - t) + 129 * t)
                g = int(189 * (1 - t) + 140 * t)
                b = int(248 * (1 - t) + 248 * t)
                _blend(rgba, size, x, y, r, g, b, hit / 4.0)

    # Тёмно-синий внутренний силуэт папки
    fx0, fy0 = size * 0.20, size * 0.30
    fx1, fy1 = size * 0.80, size * 0.75
    tx0, ty0 = size * 0.20, size * 0.23
    tx1, ty1 = size * 0.45, size * 0.36
    fr = size * 0.06
    for y in range(size):
        for x in range(size):
            hit = 0
            for sx, sy in samples:
                px, py = x + sx, y + sy
                if _inside_rounded_rect(px, py, fx0, fy0, fx1, fy1, fr) or _inside_rounded_rect(px, py, tx0, ty0, tx1, ty1, fr * 0.7):
                    hit += 1
            if hit:
                _blend(rgba, size, x, y, 15, 23, 42, hit / 4.0)

    # Светлые полоски (чистота/сортировка) внутри папки
    for row_idx, width_frac in enumerate((0.40, 0.30, 0.20)):
        bx0 = size * 0.30
        bx1 = bx0 + size * width_frac
        by0 = size * (0.43 + row_idx * 0.095)
        by1 = by0 + size * 0.048
        br = size * 0.02
        for y in range(size):
            for x in range(size):
                hit = 0
                for sx, sy in samples:
                    if _inside_rounded_rect(x + sx, y + sy, bx0, by0, bx1, by1, br):
                        hit += 1
                if hit:
                    _blend(rgba, size, x, y, 56, 189, 248, hit / 4.0)

    return _encode_png(size, size, rgba)


def build_ico(out_path: Path) -> None:
    sizes = (64, 32)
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
    target = Path(__file__).resolve().parent / "pc_tidy.ico"
    build_ico(target)
    print(f"Icon saved: {target} ({target.stat().st_size} bytes)")
