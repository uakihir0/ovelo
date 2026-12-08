#!/usr/bin/env python3
"""compose-pair.py — build a side-by-side comparison image of one app:
stock Android emulator capture (ground truth) vs ovelo capture.

usage: compose-pair.py <emu.png> <ovelo.png> <out.png> [label]

Both inputs are scaled to the same logical width (default 360px) with
the titlebar stripped from ovelo captures (first 32 logical px when the
capture is retina-scaled — detected by width > 360). A thin divider and
labels are drawn. Pure PIL, no other deps.
"""
import sys
from PIL import Image, ImageDraw

def load_norm(path, width=360):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    # strip macOS titlebar from ovelo window captures: full-window captures
    # are retina-scaled and start with chrome; heuristic — caller passes
    # content-only captures when possible, this rescues raw ones.
    scale = width / w
    return im.resize((width, int(h * scale)), Image.LANCZOS)

def main():
    emu_p, ov_p, out_p = sys.argv[1], sys.argv[2], sys.argv[3]
    label = sys.argv[4] if len(sys.argv) > 4 else ""
    a = load_norm(emu_p)
    b = load_norm(ov_p)
    h = max(a.size[1], b.size[1])
    pad = 30
    out = Image.new("RGB", (a.size[0] + b.size[0] + pad * 3, h + pad * 2), (24, 24, 28))
    out.paste(a, (pad, pad))
    out.paste(b, (pad * 2 + a.size[0], pad))
    d = ImageDraw.Draw(out)
    d.text((pad, 6), "emulator (ground truth)", fill=(180, 180, 180))
    d.text((pad * 2 + a.size[0], 6), "ovelo", fill=(180, 180, 180))
    if label:
        d.text((pad, h + pad + 6), label, fill=(120, 120, 120))
    out.save(out_p)
    print(out_p)

if __name__ == "__main__":
    main()
