#!/usr/bin/env python3
"""strictcompare.py <pkg> — quantitative truth-vs-ovelo comparison.
Prints diff metrics and writes a 3-panel sheet: truth | ovelo | diff heatmap.
Usage: python3 strictcompare.py <pkg> [truth_page]"""
import os, re, sys
import numpy as np
from PIL import Image

def load_truth(fdref, pkg, page=1):
    cands = sorted(f for f in os.listdir(fdref) if f.startswith(pkg + '_'))
    if not cands: return None, None
    pick = None
    for f in cands:
        m = re.search(r'_(\d+)\.png$', f)
        if m and int(m.group(1)) == page: pick = f; break
    if pick is None: pick = cands[0]
    return Image.open(os.path.join(fdref, pick)).convert('RGB'), pick

def content_crop(img):
    """strip mac shadow: columns/rows that are near-black on every line"""
    a = np.asarray(img.convert('RGB'))
    nonblack = (a.sum(axis=2) > 30)
    cols = np.where(nonblack.any(axis=0))[0]
    rows = np.where(nonblack.any(axis=1))[0]
    if len(cols) == 0 or len(rows) == 0: return img
    return img.crop((int(cols.min()), int(rows.min()), int(cols.max())+1, int(rows.max())+1))

def compare(pkg, fdref=os.path.expanduser('~/ovelo-work/fdref'),
            base='/Users/devin/repos/ovelo/docs/app-screenshots', page=1):
    mine_p = os.path.join(base, pkg, 'main.png')
    if not os.path.exists(mine_p): return None
    # truth page-1 is not always the main screen (drawer open, mid-flow
    # states) — evaluate every available page and keep the closest pairing.
    cands = sorted(f for f in os.listdir(fdref) if f.startswith(pkg + '_'))
    if not cands: return None
    best = None
    for f in cands[:4]:
        r = _compare_one(pkg, os.path.join(fdref, f), mine_p, f)
        if r and (best is None or r['mean'] < best['mean']):
            best = r
    return best

def _compare_one(pkg, truth_path, mine_p, tf):
    truth = Image.open(truth_path).convert('RGB')
    full = Image.open(mine_p).convert('RGB')
    w, h = full.size
    mine = content_crop(full.crop((0, 32, w, h)))
    # normalize: same width, align tops, crop to shorter height
    tw = 400
    tscaled = truth.resize((tw, int(truth.size[1] * tw / truth.size[0])))
    mscaled = mine.resize((tw, int(mine.size[1] * tw / mine.size[0])))
    H = min(tscaled.size[1], mscaled.size[1])
    t2, m2 = tscaled.crop((0, 0, tw, H)), mscaled.crop((0, 0, tw, H))
    ta = np.asarray(t2, dtype=np.int16); ma = np.asarray(m2, dtype=np.int16)
    d = np.abs(ta - ma).sum(axis=2)
    mean = float(d.mean())
    p30 = float((d < 30).mean() * 100)
    p100 = float((d < 100).mean() * 100)
    # brightness delta: large gaps mean the truth was captured in dark mode
    # and the probe in light (DayNight correct behavior) — a theme-state
    # artifact, not a layout defect.
    tb = float(np.asarray(t2.convert('L')).mean())
    mb = float(np.asarray(m2.convert('L')).mean())
    bdelta = abs(tb - mb)
    # heatmap: white=match, red=diff
    heat = np.clip(d.astype(np.float32) / 3.0, 0, 255).astype(np.uint8)
    him = np.zeros((H, tw, 3), dtype=np.uint8)
    him[..., 0] = heat; him[..., 1] = 255 - heat; him[..., 2] = 255 - heat
    out = Image.new('RGB', (tw * 3 + 16, H), (30, 30, 30))
    out.paste(t2, (0, 0)); out.paste(m2, (tw + 8, 0)); out.paste(Image.fromarray(him), (tw * 2 + 16, 0))
    outp = os.path.expanduser(f'~/ovelo-work/compares/strict_{pkg}.png')
    out.save(outp)
    return dict(pkg=pkg, mean=round(mean, 1), p30=round(p30, 1), p100=round(p100, 1), sheet=outp, truth=tf, bdelta=round(bdelta, 1))

if __name__ == '__main__':
    pkgs = sys.argv[1:]
    results = []
    for pkg in pkgs:
        r = compare(pkg)
        if r: results.append(r)
        else: print(f'{pkg}: no truth or no capture', file=sys.stderr)
    results.sort(key=lambda r: r['mean'])
    for r in results:
        theme = ' THEME-MISMATCH?' if r.get('bdelta', 0) > 60 else ''
        print(f"{r['pkg']}: mean={r['mean']} within30={r['p30']}% within100={r['p100']}% bdelta={r.get('bdelta', 0)}{theme}")
