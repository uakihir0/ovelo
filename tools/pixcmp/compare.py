#!/usr/bin/env python3
"""Quantitative pixel comparison: fastlane reference vs ovelo capture.
Usage: compare.py <ref.png> <ovelo-capture.png> [label]
Prints mean-abs-diff and significant-diff percent; writes side-by-side."""
import sys
from PIL import Image, ImageChops

def crop_black(im):
    px = im.load(); w,h = im.size
    def nonblack_row(y): return any(sum(px[x,y]) > 60 for x in range(0,w,6))
    def nonblack_col(x): return any(sum(px[x,y]) > 60 for y in range(0,h,6))
    top = next((y for y in range(h) if nonblack_row(y)), 0)
    bot = next((y for y in range(h-1,-1,-1) if nonblack_row(y)), h-1)
    left = next((x for x in range(w) if nonblack_col(x)), 0)
    right = next((x for x in range(w-1,-1,-1) if nonblack_col(x)), w-1)
    return im.crop((left,top,right+1,bot+1))

ref = Image.open(sys.argv[1]).convert('RGB')
ov = crop_black(Image.open(sys.argv[2]).convert('RGB'))
w,h = ov.size
ov = ov.crop((0, int(h*0.055), w, h))  # mac title bar
W,H = 360, 800
ref_n = ref.resize((W,H))
ov_n = ov.resize((W,H))
diff = ImageChops.difference(ref_n, ov_n)
hist = diff.histogram()
total = W*H
means = []
for c in range(3):
    ch = hist[c*256:(c+1)*256]
    means.append(sum(i*v for i,v in enumerate(ch))/total)
pxd = diff.load()
sig = sum(1 for y in range(0,H,2) for x in range(0,W,2) if max(pxd[x,y]) > 40)
pct = sig/(W/2*H/2)*100
label = sys.argv[3] if len(sys.argv) > 3 else "cmp"
print(f"{label}: mean-abs-diff={sum(means)/3:.1f}/255 significant-diff={pct:.1f}%")
sbs = Image.new('RGB', (W*2+20, H), (30,30,30))
sbs.paste(ref_n, (0,0)); sbs.paste(ov_n, (W+20,0))
out = f"/tmp/pixcmp-{label}.png"
sbs.save(out)
print("side-by-side:", out)
