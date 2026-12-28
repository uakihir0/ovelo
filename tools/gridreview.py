#!/usr/bin/env python3
"""gridreview.py <results-files...> — build montage grids of sweep shots
for visual review. Usage: python3 gridreview.py out.png shotsdir results...
only includes pkgs with qcolors>=300 not already in compat.md (heuristic).
"""
import sys, os, re
from PIL import Image, ImageDraw

out = sys.argv[1]
shotsdir = sys.argv[2]
minqc = int(os.environ.get('MINQC', '300'))
cands = {}
for f in sys.argv[3:]:
    for line in open(f):
        m = re.search(r'qcolors=(\d+)', line)
        if m and int(m.group(1)) >= minqc:
            pkg = line.split()[0]
            cands[pkg] = max(int(m.group(1)), cands.get(pkg, 0))
compat = open('/Users/devin/repos/ovelo/docs/compat.md').read().lower()
tiles = []
for pkg, qc in sorted(cands.items(), key=lambda x: -x[1]):
    parts = pkg.lower().split('.')
    key = parts[-1] if len(parts[-1]) > 4 else (parts[-2] if len(parts) > 1 else parts[-1])
    if key in compat:
        continue
    p = os.path.join(shotsdir, pkg + '.png')
    if os.path.exists(p):
        tiles.append((pkg, p, qc))
print(len(tiles), 'uncounted candidates')
sc = 0.42; cols = 5
thumbs = []
maxw = maxh = 0
for pkg, f, qc in tiles:
    im = Image.open(f).convert('RGB')
    im.thumbnail((int(im.width*sc), int(im.height*sc)))
    thumbs.append((pkg, im, qc)); maxw = max(maxw, im.width); maxh = max(maxh, im.height)
if not thumbs:
    sys.exit(0)
rows = (len(thumbs)+cols-1)//cols
g = Image.new('RGB', (cols*(maxw+8), rows*(maxh+22)), (20, 20, 20))
dr = ImageDraw.Draw(g)
for i, (pkg, im, qc) in enumerate(thumbs):
    x = (i % cols)*(maxw+8); y = (i//cols)*(maxh+22)
    g.paste(im, (x, y+18))
    dr.text((x+3, y+3), f'{pkg} q{qc}', fill=(255, 255, 100))
g.save(out)
print('grid:', out)
