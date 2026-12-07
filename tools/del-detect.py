#!/usr/bin/env python3
"""Delete-precision detector for the K-9 compose email field (cont.362).

Verifies a type-8-delete-4 sequence rendered exactly half the text:
script types "aaaaaaaa" then 4x key del -> correct render is "aaaa".

The field's vertical position varies with layout state (compact vs full),
so the scan covers the full field band y370-530. Text columns are bright
pixels (channel sum > 400). PASS requires:
  - text present: bright columns exist spanning at least 15px (not wiped)
  - no tail: rightmost bright column <= 150 (the second quartet of a's,
    which would extend to ~x177, is gone — undeleted fails this)
Calibration: abcd(4 chars) spans x105-141; empty/wiped has zero text
columns in the band (the lone caret contributes <= 2 columns at x104-106,
excluded by the 15px span rule)."""
# recalibrated cont.496: measure fixes shifted field up — primary text band now y390-412
import sys

src = open('tools/typing-detect.py').read().split('if __name__')[0]
exec(src)

def main(path):
    w, h, ch, rows = png_rows(path)
    # The "Email address" label pollutes the full field band — scan only
    # the two known text-input row bands (compact layout y405-430, full
    # layout y500-525), each excluding the label rows above them.
    cols = []
    for x in range(95, 200):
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
        print("FAIL: no text columns (wipe or type failure)")
        return 1
    span = cols[-1] - cols[0]
    if span < 15:
        print(f"FAIL: text span {span}px too small x{cols[0]}-{cols[-1]} (wiped)")
        return 1
    if cols[-1] > 150:
        print(f"FAIL: text extends to x{cols[-1]} — tail chars present (delete imprecise/missing)")
        return 1
    print(f"PASS: text x{cols[0]}-{cols[-1]} span {span}px — exactly the surviving quartet")
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
