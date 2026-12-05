#!/usr/bin/env python3
"""Bright-column detector for typed text in a K-9 email-field capture.

Counts columns in x 190..420 (beyond the floating label's width) that carry
bright pixels anywhere in y 390..545. Typed text extends into that range
(~40 columns when "test@example.com" renders); an empty field with only the
label and cursor scores ~8. Threshold at 20. Calibrated in cont.245."""
import sys
import zlib


def png_rows(path):
    data = open(path, "rb").read()
    pos = 8
    w = h = 0
    idat = b""
    while pos < len(data):
        ln = int.from_bytes(data[pos : pos + 4], "big")
        typ = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + ln]
        if typ == b"IHDR":
            w = int.from_bytes(chunk[0:4], "big")
            h = int.from_bytes(chunk[4:8], "big")
            ct = chunk[9]
        elif typ == b"IDAT":
            idat += chunk
        pos += 12 + ln
    raw = zlib.decompress(idat)
    ch = {0: 1, 2: 3, 4: 2, 6: 4}[ct]
    stride = w * ch
    prev = bytearray(stride)
    i = 0
    rows = []
    for y in range(h):
        f = raw[i]
        i += 1
        line = bytearray(raw[i : i + stride])
        i += stride
        if f == 1:
            for x in range(ch, stride):
                line[x] = (line[x] + line[x - ch]) & 255
        elif f == 2:
            for x in range(stride):
                line[x] = (line[x] + prev[x]) & 255
        elif f == 3:
            for x in range(stride):
                a = line[x - ch] if x >= ch else 0
                line[x] = (line[x] + ((a + prev[x]) >> 1)) & 255
        elif f == 4:
            for x in range(stride):
                a = line[x - ch] if x >= ch else 0
                b = prev[x]
                c = prev[x - ch] if x >= ch else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        rows.append(bytes(line))
        prev = line
    return w, h, ch, rows


def bright_columns(path):
    w, h, ch, rows = png_rows(path)
    cols = set()
    for y in range(390, 545):
        if y >= h:
            break
        for x in range(190, 420):
            o = x * ch
            if ch >= 3 and rows[y][o] + rows[y][o + 1] + rows[y][o + 2] > 420:
                cols.add(x)
    return len(cols)


if __name__ == "__main__":
    n = bright_columns(sys.argv[1])
    print(n)
    sys.exit(0 if n >= 20 else 1)
