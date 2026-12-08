#!/usr/bin/env python3
import sys
"""Bright-column detector for typed text in a K-9 email-field capture.

v4 (cont.508): two layout generations exist in this runtime because the
delayed recomposition relayouts the onboarding screen — pre-recomposition
the typed text sits at y494-512, post-recomposition at y405-423 (capture
coords). The scan covers both bands from the text-start x100, threshold 100.
v3 (x195-420, y394-406) silently missed everything: x195 starts mid-string
for short inputs, and neither band matched a generation — captures with the
full typed string visible measured 0-7 and screen_hint then misread the
text pixels as the welcome band. v4 calibration on ground-truth captures:
typed pre-recomp 205, typed post-recomp 205-495, empty field 52, so
threshold 100 separates with >2x margin both ways."""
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
    """v4 (cont.508): bright PIXEL count across both layout generations —
    x100-430, y405-423 (post-recomposition text position) plus y494-512
    (pre-recomposition position). Calibrated: typed 205-495, empty 52."""
    w, h, ch, rows = png_rows(path)
    n = 0
    for y0, y1 in ((405, 423), (494, 512)):
        for y in range(y0, y1):
            if y >= h:
                break
            for x in range(100, 430):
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
    # OCR assertion (cont.804): the bright-pixel metric went vacuous when
    # theme resolution moved K-9 to its correct light rendering — the
    # light background alone exceeded the brightness threshold, so the
    # metric could no longer distinguish typed from empty. OCR reads the
    # field text directly regardless of theme.
    sys.path.insert(0, "tools")
    import ocrfield
    path = sys.argv[1] if len(sys.argv) < 3 else sys.argv[-1]
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        if tok.startswith("test@example"):
            print(f"PASS: OCR field reads '{tok}' — typed text visible")
            sys.exit(0)
    print(f"FAIL: no test@example* in OCR field band: {rows!r}")
    sys.exit(1)
