#!/usr/bin/env python3
"""Bright-column detector for typed text in a K-9 email-field capture.

Counts bright pixels in the typed-text tail region (x195-420, y394-406).
Threshold 30. Calibrated in cont.299 against ground-truth captures: typed 158,
welcome-screen furniture 0, get-started 8. v1 was void — see cont.299.
Recalibrated cont.496 after the measure-correctness fixes (78482bab, c7fdadd4,
80519ac0) shifted the field layout upward — the old y406-418 window now lands
on the welcome screen's Get-started button band. v3 calibration: typed 100,
welcome 8, empty field 0."""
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
    """v3 (cont.496): bright PIXEL count in x195-420, y394-406 — the typed
    text tail region after the measure fixes shifted the layout upward.
    v2 used y406-418, now the welcome Get-started button band (false PASS).
    Calibrated: typed 100, welcome 8, empty field 0."""
    w, h, ch, rows = png_rows(path)
    n = 0
    for y in range(394, 406):
        if y >= h:
            break
        for x in range(195, 420):
            o = x * ch
            if ch >= 3 and rows[y][o] + rows[y][o + 1] + rows[y][o + 2] > 420:
                n += 1
    return n


def screen_hint(path):
    """Best-effort screen attribution for harness diagnostics (cont.299):
    welcome = sign-in box border band (y396-404) hot; getstarted = tagline
    band (y420-424) hot; otherwise 'other' (possibly the field screen)."""
    w, h, ch, rows = png_rows(path)

    def px(x0, x1, y0, y1):
        n = 0
        for y in range(y0, min(y1, h)):
            for x in range(x0, x1):
                o = x * ch
                if ch >= 3 and rows[y][o] + rows[y][o + 1] + rows[y][o + 2] > 420:
                    n += 1
        return n

    if px(195, 420, 406, 418) > 60:
        return "welcome-or-addaccount"
    if px(90, 420, 424, 436) > 60:
        return "getstarted-splash"
    return "other"


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "screenhint":
        print(screen_hint(sys.argv[2]))
        sys.exit(0)
    n = bright_columns(sys.argv[1] if len(sys.argv) < 3 else sys.argv[-1])
    print(n)
    sys.exit(0 if n >= 30 else 1)
