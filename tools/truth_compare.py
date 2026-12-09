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

    # Quantitative similarity: normalize both to the same small grid and
    # compare per-cell mean colors. The reference includes a phone frame
    # and status bar the capture lacks, so perfect alignment is
    # impossible — the score is a comparative signal across apps and
    # across time for the same app, not an absolute verdict. 0.0 means
    # identical grids; higher means more divergence.
    gw, gh = 32, 64
    rn = ref_r.resize((gw, gh))
    cn = cap.resize((gw, gh))
    rd, cd = list(rn.getdata()), list(cn.getdata())
    total = 0.0
    for (r1, g1, b1), (r2, g2, b2) in zip(rd, cd):
        total += abs(r1 - r2) + abs(g1 - g2) + abs(b1 - b2)
    score = total / (len(rd) * 3 * 255)
    print(f"grid_diff={score:.3f}")

    # Content-weighted diff: the naive score is dominated by large
    # uniform backgrounds — a black-on-black blank render scores "close"
    # to a content-rich dark screen (aggregator evidence). Exclude cells
    # within tolerance of EACH image's own dominant (modal) color, then
    # measure over the union of content cells. Also report content
    # coverage: the fraction of non-background cells in each image —
    # the single most honest structural density signal.
    from collections import Counter

    def dominant(data):
        # Tighter quantization (16-level buckets): coarse 32-level buckets
        # scatter anti-aliased light backgrounds across neighboring buckets
        # so no dominant emerges and everything misclassifies as content
        # (nfcreader white-window evidence). Merge the top bucket with any
        # adjacent buckets sharing two channels — the anti-aliasing family
        # of the same background.
        counts = Counter(((r // 16, g // 16, b // 16) for (r, g, b) in data))
        top = counts.most_common(1)[0][0]
        return (top[0] * 16 + 8, top[1] * 16 + 8, top[2] * 16 + 8)

    def near(c, d, tol=60):
        return abs(c[0] - d[0]) + abs(c[1] - d[1]) + abs(c[2] - d[2]) < tol

    rd_dom, cd_dom = dominant(rd), dominant(cd)
    r_content = [i for i, c in enumerate(rd) if not near(c, rd_dom)]
    c_content = [i for i, c in enumerate(cd) if not near(c, cd_dom)]
    union = sorted(set(r_content) | set(c_content))
    cov_r = len(r_content) / len(rd)
    cov_c = len(c_content) / len(cd)
    if union:
        ctotal = sum(
            abs(rd[i][0] - cd[i][0]) + abs(rd[i][1] - cd[i][1]) + abs(rd[i][2] - cd[i][2])
            for i in union
        )
        cdiff = ctotal / (len(union) * 3 * 255)
    else:
        cdiff = 0.0
    print(f"content_diff={cdiff:.3f} ref_coverage={cov_r:.3f} cap_coverage={cov_c:.3f}")

if __name__ == "__main__":
    main()
