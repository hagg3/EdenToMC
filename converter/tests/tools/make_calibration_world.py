#!/usr/bin/env python3
"""Writes the O.0 calibration world (256z, version 5) — see working/ROADMAP.md row O.0.

Layout (Eden axes: x east-ish, y = second horizontal, z = vertical; MC: x, z, y):
  stone pad at z=64, specimen at z=65, BRICK (13) marker at +x and SLATE (14) marker at +y.
  Rows of specimens, 3 apart in x starting x=2, row y values:
    y=2   ramps   24..39  (family = (id-24)//4, direction = (id-24)%4 -> S/W/N/E)
    y=6   wedges  40..55
    y=10  doors   66..69, each with 70 (upper half) directly above at z=66
    y=14  portals 75..78, each with 79 (top half) directly above at z=66
  Long CLOUD (19) wall along y=0 (the world's -y edge) and along x=0 (-x edge) at z=65,
  so every specimen's position relative to a known edge is unambiguous.
Usage: make_calibration_world.py OUT.eden
"""
import struct, sys

BAND = 8192
CX0, CY0 = 4096, 4096
COLS_X = 4  # columns 4096..4099 -> x 0..63

def main(out):
    cols = {}
    def put(x, y, z, t, paint=0):
        cx, lx = divmod(x, 16)
        cy, ly = divmod(y, 16)
        col = cols.setdefault((CX0 + cx, CY0 + cy), bytearray(16 * BAND))
        b, lz = divmod(z, 16)
        i = lx * 256 + ly * 16 + lz
        col[b * BAND + i] = t
        col[b * BAND + 4096 + i] = paint
    for x in range(COLS_X * 16):
        put(x, 0, 65, 19)
    for y in range(16):
        put(0, y, 65, 19)
    def specimen(x, y, t, upper=None):
        for dx in range(-1, 3):
            for dy in range(-1, 3):
                if x + dx >= 0 and y + dy >= 0:
                    put(x + dx, y + dy, 64, 2)
        put(x, y, 65, t)
        if upper:
            put(x, y, 66, upper)
        put(x + 1, y, 65, 13)
        put(x, y + 1, 65, 14)
    for i, t in enumerate(range(24, 40)): specimen(2 + 3 * i, 2, t)
    for i, t in enumerate(range(40, 56)): specimen(2 + 3 * i, 6, t)
    for i, t in enumerate(range(66, 70)): specimen(2 + 3 * i, 10, t, upper=70)
    for i, t in enumerate(range(75, 79)): specimen(2 + 3 * i, 14, t, upper=79)

    out_b = bytearray(192)
    offs = []
    for key in sorted(cols):
        offs.append((key, len(out_b)))
        out_b += cols[key]
    out_b += bytes(400 * 60)
    dir_off = len(out_b)
    for (cx, cy), off in offs:
        out_b += struct.pack('<iiQ', cx, cy, off)
    sx, sy = CX0 * 16 + 4.0, CY0 * 16 + 4.0
    out_b[0:4] = struct.pack('<i', 1)
    out_b[4:16] = struct.pack('<fff', sx, 66.0, sy)
    out_b[16:28] = struct.pack('<fff', sx, 66.0, sy)
    out_b[32:40] = struct.pack('<Q', dir_off)
    out_b[40:40 + 11] = b'Calibration'
    out_b[92:96] = struct.pack('<i', 5)
    open(out, 'wb').write(out_b)

main(sys.argv[1])
