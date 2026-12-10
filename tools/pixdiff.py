#!/usr/bin/env python3
"""pixdiff.py ref.png capture.png — print the count of differing pixels.
Tolerance comparison for canonical captures: exact-md5 pins break on
sub-per-mille icon alpha timing (cont.881); a rendering regression moves
thousands of pixels, icon jitter moves dozens."""
import sys
from PIL import Image, ImageChops

a = Image.open(sys.argv[1]).convert("RGB")
b = Image.open(sys.argv[2]).convert("RGB")
if a.size != b.size:
    print(10**9)
    sys.exit(0)
diff = ImageChops.difference(a, b)
n = sum(1 for p in diff.getdata() if p != (0, 0, 0))
print(n)
