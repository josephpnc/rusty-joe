#!/usr/bin/env python3
"""Draws macos/RustyJoe.icns from the pixel grids in macos/icon.

Run it again only when the logo changes: scripts/icon.py
Each grid file lists its colours (letter, then colour), a blank line, then the
picture as rows of letters, with a dot for a clear pixel. The script fits the
picture to the shape macOS expects of an app icon.
"""
import pathlib, struct, subprocess, tempfile, zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Icon size in pixels, and which grid to use. As the design says, the simpler
# 16-square drawing takes over below 64 pixels.
SIZES = {16: 16, 32: 16, 64: 32, 128: 32, 256: 32, 512: 32, 1024: 32}
NAMES = {16: ["16x16"], 32: ["16x16@2x", "32x32"], 64: ["32x32@2x"], 128: ["128x128"],
         256: ["128x128@2x", "256x256"], 512: ["256x256@2x", "512x512"], 1024: ["512x512@2x"]}
# The shape of a Mac app icon: a rounded square, this much of the canvas wide,
# with corners of this radius. An icon of any other shape is shrunk by macOS
# and set on a grey tile.
SHAPE, RADIUS = 824 / 1024, 185.4 / 1024


def grid(squares):
    colours, rows = (ROOT / f"macos/icon/logo-{squares}.txt").read_text().split("\n\n")
    palette = {}
    for line in colours.splitlines():
        letter, colour = line.split()
        palette[letter] = bytes.fromhex(colour[1:])
    rows = rows.split()
    # The drawing has its own clipped corners and, at 32 squares, a grey edge.
    # macOS supplies the shape, so both are painted over with the tile inside.
    edge = squares // 16
    inside = lambda n: min(max(n, edge), squares - 1 - edge)
    return [[palette[rows[inside(y)][inside(x)]] for x in range(squares)] for y in range(squares)]


def covered(x, y, size):
    """Whether the point is inside the icon shape."""
    half, radius = size * SHAPE / 2, size * RADIUS
    dx, dy = abs(x - size / 2), abs(y - size / 2)
    if dx > half or dy > half:
        return False
    cx, cy = max(dx - (half - radius), 0), max(dy - (half - radius), 0)
    return cx * cx + cy * cy <= radius * radius


def png(size, squares):
    art, left, width = grid(squares), size * (1 - SHAPE) / 2, size * SHAPE
    lines = []
    for y in range(size):
        line = bytearray(b"\x00")
        for x in range(size):
            # Sixteen samples a pixel give the shape a smooth edge.
            hits = sum(covered(x + (i + 0.5) / 4, y + (j + 0.5) / 4, size)
                       for i in range(4) for j in range(4))
            column = min(max(int((x + 0.5 - left) / width * squares), 0), squares - 1)
            row = min(max(int((y + 0.5 - left) / width * squares), 0), squares - 1)
            line += art[row][column] + bytes([hits * 255 // 16])
        lines.append(bytes(line))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"".join(lines), 9)) + chunk(b"IEND", b""))


with tempfile.TemporaryDirectory() as folder:
    iconset = pathlib.Path(folder) / "RustyJoe.iconset"
    iconset.mkdir()
    for size, squares in SIZES.items():
        for name in NAMES[size]:
            (iconset / f"icon_{name}.png").write_bytes(png(size, squares))
    subprocess.run(["iconutil", "--convert", "icns", "--output", ROOT / "macos/RustyJoe.icns", iconset],
                   check=True)
print("Wrote macos/RustyJoe.icns")
