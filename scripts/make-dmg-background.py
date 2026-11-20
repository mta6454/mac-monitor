#!/usr/bin/env python3
"""Writes the DMG window background: a soft grey gradient with an arrow from the app icon to the
Applications shortcut. Pure standard library (zlib), no image libraries needed.

usage: make-dmg-background.py <out.png>

Sizes are in window points; the PNG is drawn at 2x and tagged 144 dpi so Finder shows it at
540x300 pt, sharp on Retina screens. The icon positions in make-dmg.sh (x=140 and x=400, y=150)
must stay in line with the arrow drawn here.
"""
import struct
import sys
import zlib

W_PT, H_PT, SCALE = 540, 300, 2
W, H = W_PT * SCALE, H_PT * SCALE
TOP, BOTTOM = (247, 247, 249), (233, 233, 238)
ARROW = (150, 150, 162)
SUBSAMPLES = 4  # per axis: 16 samples per edge pixel for smooth edges

# Arrow in points, centred in the gap between the icons (x = 270) on the icon row (y = 150).
CY = 150
SHAFT = (215, CY - 7, 285, CY + 7)  # x0, y0, x1, y1
HEAD = [(281, CY - 25), (281, CY + 25), (325, CY)]


def in_shaft(x, y):
    return SHAFT[0] <= x <= SHAFT[2] and SHAFT[1] <= y <= SHAFT[3]


def in_head(x, y):
    (ax, ay), (bx, by), (cx, cy) = HEAD

    def side(px, py, qx, qy, rx, ry):
        return (px - rx) * (qy - ry) - (qx - rx) * (py - ry)

    d1, d2, d3 = side(x, y, ax, ay, bx, by), side(x, y, bx, by, cx, cy), side(x, y, cx, cy, ax, ay)
    has_neg = d1 < 0 or d2 < 0 or d3 < 0
    has_pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (has_neg and has_pos)


def coverage(px, py):
    """Share (0..1) of pixel (px, py) covered by the arrow."""
    hit = 0
    for sy in range(SUBSAMPLES):
        for sx in range(SUBSAMPLES):
            x = (px + (sx + 0.5) / SUBSAMPLES) / SCALE
            y = (py + (sy + 0.5) / SUBSAMPLES) / SCALE
            if in_shaft(x, y) or in_head(x, y):
                hit += 1
    return hit / (SUBSAMPLES * SUBSAMPLES)


def blend(a, b, t):
    return tuple(round(a[i] * (1 - t) + b[i] * t) for i in range(3))


def chunk(tag, body):
    return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))


def main(out):
    x0, x1 = int(SHAFT[0] * SCALE) - 2, int(HEAD[2][0] * SCALE) + 2
    y0, y1 = int((CY - 25) * SCALE) - 2, int((CY + 25) * SCALE) + 2
    rows = []
    for y in range(H):
        bg = blend(TOP, BOTTOM, y / (H - 1))
        row = bytearray([0])  # PNG filter type: none
        for x in range(W):
            c = coverage(x, y) if x0 <= x <= x1 and y0 <= y <= y1 else 0.0
            row += bytes(blend(bg, ARROW, c) if c else bg)
        rows.append(bytes(row))
    dpi = 5669  # pixels per metre = 144 dpi
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0))
        + chunk(b"pHYs", struct.pack(">IIB", dpi, dpi, 1))
        + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
        + chunk(b"IEND", b"")
    )
    with open(out, "wb") as f:
        f.write(png)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
