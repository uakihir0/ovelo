#!/usr/bin/env python3
"""Compare wiz-probe shots against ms-shots baselines; report apps whose
rendering changed substantially (wizard breakthrough candidates)."""
import os, sys
from PIL import Image, ImageChops
import math

def sig(p):
    try:
        im=Image.open(p).convert('L')
        im.thumbnail((64,128))
        return list(im.getdata())
    except Exception:
        return None

def diff(a,b):
    if not a or not b or len(a)!=len(b): return 0.0
    n=len(a)
    d=sum(1 for i in range(n) if abs(a[i]-b[i])>24)
    return d/n

shotdir=sys.argv[1] if len(sys.argv)>1 else '/tmp/wiz18-shots'
out=[]
for f in sorted(os.listdir(shotdir)):
    p=f.replace('.png','')
    ms=f'/tmp/ms-shots/{f}'
    wz=f'{shotdir}/{f}'
    if not os.path.exists(ms):
        continue
    r=diff(sig(ms),sig(wz))
    out.append((r,p))
out.sort(reverse=True)
for r,p in out:
    print(f'{r:.2f} {p}')
