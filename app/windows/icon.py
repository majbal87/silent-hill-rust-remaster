# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

"""The game's icon for Windows, app/windows/AppIcon.ico, made from the Mac's (app/macos/AppIcon.icns): the same drawings.

    python app/windows/icon.py

The Mac's file holds 32, 64, 128 and 256 pixels as PNG pictures and 16 as packed colour planes. Windows takes the 256 as
it is; the others are written as its plain bitmaps, which every program reads. 48 (the desktop's own size) is the 64's,
averaged down (the small drawings have no lettering). Run once when the icon changes; the result is kept in the tree.
"""
import os, struct, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
data = open(os.path.join(HERE, "..", "macos", "AppIcon.icns"), "rb").read()
parts, at = {}, 8
while at < len(data):
    kind, length = data[at:at + 4].decode(), struct.unpack(">I", data[at + 4:at + 8])[0]
    parts[kind] = data[at + 8:at + length]
    at += length


def planes(packed, side):
    """The 16 pixel picture's four planes (alpha, red, green, blue), unpacked."""
    out, i, body = bytearray(), 0, packed[4:]
    while i < len(body):
        n = body[i]
        i += 1
        if n < 128:
            out += body[i:i + n + 1]
            i += n + 1
        else:
            out += bytes([body[i]]) * (n - 125)
            i += 1
    size = side * side
    assert len(out) >= 4 * size, "the packed picture is short"
    return [tuple(out[p * size + k] for p in (1, 2, 3, 0)) for k in range(size)]


def png(raw):
    """A PNG's pixels (8 bits a channel, no interlace), as rows of red, green, blue, alpha."""
    at, body = 8, b""
    while at < len(raw):
        n, kind = struct.unpack(">I4s", raw[at:at + 8])
        if kind == b"IHDR":
            w, h, depth, colour, _, _, lace = struct.unpack(">IIBBBBB", raw[at + 8:at + 21])
        elif kind == b"IDAT":
            body += raw[at + 8:at + 8 + n]
        at += 12 + n
    assert depth == 8 and lace == 0 and colour in (2, 6), (depth, colour, lace)
    step = 4 if colour == 6 else 3
    flat, line, before, out = zlib.decompress(body), w * step, bytearray(w * step), []
    for y in range(h):
        how, row = flat[y * (line + 1)], bytearray(flat[y * (line + 1) + 1:(y + 1) * (line + 1)])
        for x in range(line):
            a = row[x - step] if x >= step else 0
            b, c = before[x], before[x - step] if x >= step else 0
            if how == 4:
                p = a + b - c
                near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            row[x] = (row[x] + (0, a, b, (a + b) // 2, near if how == 4 else 0)[how]) & 255
        out.append([tuple(row[k:k + step]) + (() if step == 4 else (255,)) for k in range(0, line, step)])
        before = row
    return out


def smaller(rows, side):
    """The picture averaged down to `side`, each colour weighed by how solid its pixel is."""
    big, out = len(rows), []
    span = lambda k: [(i, min(i + 1, (k + 1) * big / side) - max(i, k * big / side)) for i in range(k * big // side, -(-(k + 1) * big // side))]
    for y in range(side):
        for x in range(side):
            total, solid, colour = 0.0, 0.0, [0.0] * 3
            for j, v in span(y):
                for i, u in span(x):
                    *c, a = rows[j][i]
                    total += u * v
                    solid += u * v * a
                    colour = [s + u * v * a * k for s, k in zip(colour, c)]
            out.append(tuple(round(s / solid) if solid else 0 for s in colour) + (round(solid / total),))
    return out


def bitmap(pixels, side):
    """Windows' own icon bitmap: the rows from the bottom, blue first, then its old one-bit mask (unused: all clear)."""
    head = struct.pack("<IiiHHIIiiII", 40, side, side * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = [pixels[y * side:(y + 1) * side] for y in reversed(range(side))]
    return head + b"".join(bytes((b, g, r, a)) for row in rows for r, g, b, a in row) + bytes(((side + 31) // 32 * 4) * side)


middle = png(parts["ic12"])
whole = lambda rows: [p for row in rows for p in row]
pictures = [(16, bitmap(planes(parts["ic04"], 16), 16)),
            (32, bitmap(whole(png(parts["ic11"])), 32)),
            (48, bitmap(smaller(middle, 48), 48)),
            (64, bitmap(whole(middle), 64)),
            (128, bitmap(whole(png(parts["ic07"])), 128)), (256, parts["ic08"])]
at, head, body = 6 + 16 * len(pictures), struct.pack("<HHH", 0, 1, len(pictures)), b""
for side, picture in pictures:
    head += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(picture), at + len(body))
    body += picture
with open(os.path.join(HERE, "AppIcon.ico"), "wb") as f:
    f.write(head + body)
print("AppIcon.ico:", ", ".join(str(side) for side, _ in pictures), "pixels,", len(head + body), "bytes")
