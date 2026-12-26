#!/usr/bin/env python3
"""Cuts Noto Sans down to the letters a PDF report needs, so that reports can be
made without any font on the computer. Only when the font is to be renewed:
  scripts/pdf_font.py NotoSans-Regular.ttf crates/ksd-rapor/font/regular.ttf"""

import struct
import sys

WANTED = [
    (0x20, 0x7E), (0xA0, 0x24F), (0x2B0, 0x2DD), (0x370, 0x3FF), (0x400, 0x45F), (0x490, 0x4FF),
    (0x1E00, 0x1EFF), (0x2010, 0x2027), (0x2030, 0x203A), (0x2070, 0x208E), (0x20A0, 0x20BF),
    (0x2116, 0x2116), (0x2122, 0x2122), (0x2190, 0x2193), (0x2212, 0x2212), (0x2248, 0x2248),
    (0x2260, 0x2265), (0xFFFD, 0xFFFD),
]


def tables(data):
    count = struct.unpack(">H", data[4:6])[0]
    out = {}
    for i in range(count):
        tag, _, start, size = struct.unpack(">4sIII", data[12 + 16 * i:28 + 16 * i])
        out[tag.decode()] = data[start:start + size]
    return out


def letters(cmap):
    """Character to glyph, from the format 4 table every font has."""
    for i in range(struct.unpack(">H", cmap[2:4])[0]):
        start = struct.unpack(">I", cmap[8 + 8 * i:12 + 8 * i])[0]
        t = cmap[start:]
        if struct.unpack(">H", t[:2])[0] == 4:
            break
    else:
        sys.exit("no usable cmap")
    n = struct.unpack(">H", t[6:8])[0] // 2
    row = lambda at, kind="H": struct.unpack(f">{n}{kind}", t[at:at + 2 * n])
    ends, starts, deltas, offsets = row(14), row(16 + 2 * n), row(16 + 4 * n), row(16 + 6 * n)
    out = {}
    for i in range(n):
        for c in range(starts[i], min(ends[i], 0xFFFE) + 1):
            g = c
            if offsets[i]:
                at = 16 + 6 * n + 2 * i + offsets[i] + 2 * (c - starts[i])
                g = struct.unpack(">H", t[at:at + 2])[0]
                if g == 0:
                    continue
            out[c] = (g + deltas[i]) & 0xFFFF
    return out


def parts(glyph):
    """Offsets of the numbers of the glyphs a compound glyph is made of."""
    if len(glyph) < 10 or struct.unpack(">h", glyph[:2])[0] >= 0:
        return
    at = 10
    while True:
        flags = struct.unpack(">H", glyph[at:at + 2])[0]
        yield at + 2, flags
        at += 4 + (4 if flags & 1 else 2)
        at += 2 if flags & 8 else 4 if flags & 0x40 else 8 if flags & 0x80 else 0
        if not flags & 0x20:
            return


def plain(glyph):
    """Without hints: the tables they need are left out."""
    if len(glyph) < 10:
        return b""
    count = struct.unpack(">h", glyph[:2])[0]
    if count >= 0:
        at = 10 + 2 * count
        size = struct.unpack(">H", glyph[at:at + 2])[0]
        out = glyph[:at] + b"\0\0" + glyph[at + 2 + size:]
    else:
        out = bytearray(glyph)
        for at, flags in parts(glyph):
            out[at - 2:at] = struct.pack(">H", flags & ~0x100)
        out = bytes(out)
    return out + b"\0" * (-len(out) % 4)


def main(source, target):
    t = tables(open(source, "rb").read())
    count = struct.unpack(">H", t["maxp"][4:6])[0]
    long = struct.unpack(">h", t["head"][50:52])[0]
    loca = struct.unpack(f">{count + 1}{'I' if long else 'H'}", t["loca"][:(count + 1) * (4 if long else 2)])
    glyph = lambda g: t["glyf"][loca[g] * (1 if long else 2):loca[g + 1] * (1 if long else 2)]
    cmap = letters(t["cmap"])
    chars = [c for a, b in WANTED for c in range(a, b + 1) if cmap.get(c)]
    order = [0]
    for c in chars:
        order.append(cmap[c])
    # Every character has a glyph of its own, in the order of the characters.
    number = {}
    for i, g in enumerate(order):
        number.setdefault(g, i)
    at = 0
    while at < len(order):
        data = glyph(order[at])
        for p, _ in parts(data):
            g = struct.unpack(">H", data[p:p + 2])[0]
            if g not in number:
                number[g] = len(order)
                order.append(g)
        at += 1
    glyf, places = b"", [0]
    for g in order:
        data = bytearray(plain(glyph(g)))
        for p, _ in parts(bytes(data)):
            data[p:p + 2] = struct.pack(">H", number[struct.unpack(">H", data[p:p + 2])[0]])
        glyf += data
        places.append(len(glyf))
    wide = struct.unpack(">H", t["hhea"][34:36])[0]
    metric = lambda g: (t["hmtx"][4 * g:4 * g + 4] if g < wide else
                        t["hmtx"][4 * wide - 4:4 * wide - 2] + t["hmtx"][4 * wide + 2 * (g - wide):][:2])
    groups = []
    for i, c in enumerate(chars, 1):
        if groups and groups[-1][1] == c - 1:
            groups[-1][1] = c
        else:
            groups.append([c, c, i])
    body = b"".join(struct.pack(">III", *g) for g in groups)
    head = bytearray(t["head"])
    head[8:12] = b"\0" * 4
    head[50:52] = struct.pack(">h", 1)
    new = {
        "cmap": struct.pack(">HHHHI", 0, 1, 3, 10, 12) + struct.pack(">HHIII", 12, 0, 16 + len(body), 0, len(groups)) + body,
        "glyf": glyf,
        "head": bytes(head),
        "hhea": t["hhea"][:34] + struct.pack(">H", len(order)),
        "hmtx": b"".join(metric(g) for g in order),
        "loca": struct.pack(f">{len(places)}I", *places),
        "maxp": t["maxp"][:4] + struct.pack(">H", len(order)) + t["maxp"][6:],
    }
    total = lambda b: sum(struct.unpack(f">{(len(b) + 3) // 4}I", b + b"\0" * (-len(b) % 4))) & 0xFFFFFFFF
    out, rows = b"", b""
    start = 12 + 16 * len(new)
    for tag in sorted(new):
        rows += struct.pack(">4sIII", tag.encode(), total(new[tag]), start + len(out), len(new[tag]))
        out += new[tag] + b"\0" * (-len(new[tag]) % 4)
    font = struct.pack(">IHHHH", 0x10000, len(new), 64, 2, 16 * len(new) - 64) + rows + out
    fix = (0xB1B0AFBA - total(font)) & 0xFFFFFFFF
    at = start + sum(len(new[k]) + (-len(new[k]) % 4) for k in sorted(new) if k < "head") + 8
    font = font[:at] + struct.pack(">I", fix) + font[at + 4:]
    open(target, "wb").write(font)
    lost = [hex(c) for a, b in WANTED[7:] for c in range(a, b + 1) if not cmap.get(c)]
    print(f"{target}: {len(chars)} characters, {len(font)} bytes; not in the font: {' '.join(lost)}")


main(*sys.argv[1:])
