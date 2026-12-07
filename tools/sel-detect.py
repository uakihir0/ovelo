#!/usr/bin/env python3
"""Shift-selection replacement detector for the K-9 compose email field
(cont.491). Script types "aaaaaaaa", shift+DPAD-left x3 (selecting the
last 3 chars), then types X. Correct render: "aaaaaX" (6 chars).
Failure modes both render 9 chars: selection dead -> "aaaaaaaaX";
caret moved but selection not extended -> "aaaaaXaaa".

PASS: text present, rightmost bright column <= 170 (6-char render ends
near x159; 9-char renders reach ~x186). Calibration shares del-detect's
~9px/char at x105 start."""
# recalibrated cont.496: measure fixes shifted field up — primary text band now y390-412
import sys

src = open('tools/typing-detect.py').read().split('if __name__')[0]
exec(src)

def main(path):
    w, h, ch, rows = png_rows(path)
    cols = []
    for x in range(95, 210):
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
    if cols[-1] > 170:
        print(f"FAIL: text extends to x{cols[-1]} — 9-char render (selection/replacement broken)")
        return 1
    print(f"PASS: text x{cols[0]}-{cols[-1]} span {span}px — 6-char replacement render")
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
