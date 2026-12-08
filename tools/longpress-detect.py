#!/usr/bin/env python3
"""Long-press word-selection replacement detector for the K-9 compose
email field. Script types "hello world", long-presses inside "world"
(selecting the word), then types X. Correct render: "hello X" (7 chars,
ends near capture x168). Failure modes render 12 chars ("hello wXorld",
"hello worldX", etc, reaching ~x213) or the unchanged 11-char string.

PASS: text present, rightmost bright column <= 178.
Calibration shares sel-detect's ~9px/char at x105 start (cont.496 bands)."""
import sys

src = open('tools/typing-detect.py').read().split('if __name__')[0]
exec(src)

def main(path):
    w, h, ch, rows = png_rows(path)
    cols = []
    for x in range(95, 240):
        cnt = 0
        for y in list(range(390, 412)) + list(range(500, 530)):
            if y >= h:
                break
            o = x * ch
            if ch >= 3 and rows[y][o] + rows[y][o+1] + rows[y][o+2] > 400:
                cnt += 1
        if cnt:
            cols.append(x)
    if not cols:
        print("FAIL: no text columns (type failure)")
        return 1
    span = cols[-1] - cols[0]
    if span < 25:
        print(f"FAIL: text span {span}px too small x{cols[0]}-{cols[-1]}")
        return 1
    if cols[-1] > 178:
        print(f"FAIL: text extends to x{cols[-1]} — long render (word selection/replacement broken)")
        return 1
    print(f"PASS: text x{cols[0]}-{cols[-1]} span {span}px — 7-char 'hello X' replacement render")
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
