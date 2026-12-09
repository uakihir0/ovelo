#!/usr/bin/env python3
"""truth-compare: build a side-by-side comparison of an F-Droid reference
screenshot (real device) and an ovelo window capture.

Usage: truth_compare.py <reference-image> <capture-image> <out.png>

The reference is resized to the capture height and pasted on the left,
the capture on the right. Quantified color counts print to stdout for
the evidence row. References live in docs/app-screenshots/references/
and are downloadable from
  https://f-droid.org/repo/<pkg>/<locale>/phoneScreenshots/<N>.<png|jpg>
(locale casing varies per package — try en-us then en-US).
"""
import sys
from PIL import Image

def main():
    ref_path, cap_path, out_path = sys.argv[1], sys.argv[2], sys.argv[3]
    ref = Image.open(ref_path).convert("RGB")
    cap = Image.open(cap_path).convert("RGB")
    h = cap.height
    ref_r = ref.resize((int(ref.width * h / ref.height), h))
    gap = 20
    canvas = Image.new("RGB", (ref_r.width + cap.width + gap, h), (24, 24, 24))
    canvas.paste(ref_r, (0, 0))
    canvas.paste(cap, (ref_r.width + gap, 0))
    canvas.save(out_path)
    print(f"ref_colors={len(set(ref_r.getdata()))} cap_colors={len(set(cap.getdata()))}")

if __name__ == "__main__":
    main()
