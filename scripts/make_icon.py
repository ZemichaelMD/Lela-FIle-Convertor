#!/usr/bin/env python3
"""Generate assets/icon.png (and icon.icns on macOS) without external libraries."""

import math
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
SCALE = 2
SIZE = 1024


def clamp(value, low, high):
    return max(low, min(high, value))


def rounded_rect(x, y, x0, y0, x1, y1, radius):
    cx = clamp(x, x0 + radius, x1 - radius)
    cy = clamp(y, y0 + radius, y1 - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius


def circle(x, y, cx, cy, radius):
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius


def triangle(x, y, p0, p1, p2):
    def sign(ax, ay, bx, by, cx, cy):
        return (ax - cx) * (by - cy) - (bx - cx) * (ay - cy)

    d1 = sign(x, y, *p0, *p1)
    d2 = sign(x, y, *p1, *p2)
    d3 = sign(x, y, *p2, *p0)
    has_neg = d1 < 0 or d2 < 0 or d3 < 0
    has_pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (has_neg and has_pos)


def render():
    n = SIZE * SCALE
    pixels = bytearray(n * n * 4)

    bg = (21, 22, 27, 255)
    edge = (44, 46, 55, 255)
    card = (30, 32, 40, 255)
    amber = (232, 172, 80, 255)
    amber_light = (245, 198, 112, 255)
    amber_dark = (188, 136, 58, 255)

    shapes = [
        (lambda x, y: rounded_rect(x, y, 44, 44, 980, 980, 210), edge),
        (lambda x, y: rounded_rect(x, y, 66, 66, 958, 958, 190), bg),
        (lambda x, y: rounded_rect(x, y, 220, 250, 804, 618, 54), amber),
        (lambda x, y: rounded_rect(x, y, 244, 274, 780, 594, 34), card),
        (lambda x, y: circle(x, y, 342, 372, 38), amber),
        (lambda x, y: triangle(x, y, (268, 570), (432, 404), (598, 570)), amber),
        (lambda x, y: triangle(x, y, (470, 570), (648, 420), (784, 570)), amber_dark),
        (lambda x, y: rounded_rect(x, y, 490, 656, 534, 784, 16), amber_light),
        (lambda x, y: triangle(x, y, (416, 766), (608, 766), (512, 906)), amber_light),
    ]

    index = 0
    for py in range(n):
        y = (py + 0.5) / SCALE
        for px in range(n):
            x = (px + 0.5) / SCALE
            color = (0, 0, 0, 0)
            for inside, fill in shapes:
                if inside(x, y):
                    color = fill
            pixels[index : index + 4] = bytes(color)
            index += 4

    # Downsample with a box filter.
    out = bytearray(SIZE * SIZE * 4)
    for y in range(SIZE):
        row = y * SIZE * 4
        src_row = (y * SCALE) * n * 4
        for x in range(SIZE):
            r = g = b = a = 0
            for dy in range(SCALE):
                base = src_row + dy * n * 4 + x * SCALE * 4
                for dx in range(SCALE):
                    i = base + dx * 4
                    alpha = pixels[i + 3]
                    r += pixels[i] * alpha
                    g += pixels[i + 1] * alpha
                    b += pixels[i + 2] * alpha
                    a += alpha
            count = SCALE * SCALE
            if a > 0:
                out[row + x * 4] = r // a
                out[row + x * 4 + 1] = g // a
                out[row + x * 4 + 2] = b // a
                out[row + x * 4 + 3] = a // count
    return out


def write_png(path, width, height, rgba):
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)


def build_icns(png_path):
    iconset = ASSETS / "icon.iconset"
    if iconset.exists():
        for child in iconset.iterdir():
            child.unlink()
        iconset.rmdir()
    iconset.mkdir()

    for size in (16, 32, 128, 256, 512):
        for factor in (1, 2):
            pixels = size * factor
            target = iconset / (
                f"icon_{size}x{size}.png"
                if factor == 1
                else f"icon_{size}x{size}@2x.png"
            )
            subprocess.run(
                ["sips", "-z", str(pixels), str(pixels), str(png_path), "--out", str(target)],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )

    subprocess.run(
        ["iconutil", "-c", "icns", str(iconset), "-o", str(ASSETS / "icon.icns")],
        check=True,
    )
    for child in iconset.iterdir():
        child.unlink()
    iconset.rmdir()


def main():
    ASSETS.mkdir(exist_ok=True)
    pixels = render()
    png = ASSETS / "icon.png"
    write_png(png, SIZE, SIZE, pixels)
    print(f"wrote {png}")

    if sys.platform == "darwin":
        try:
            build_icns(png)
            print(f"wrote {ASSETS / 'icon.icns'}")
        except (OSError, subprocess.CalledProcessError) as error:
            print(f"could not build icns: {error}", file=sys.stderr)


if __name__ == "__main__":
    main()
