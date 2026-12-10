#!/usr/bin/env python3
"""truth-wave: batch truth comparisons for a census wave's captures.

For every capture in docs/app-screenshots/assets/ tagged with the wave
number that has an F-Droid reference image in ~/ovelo-work/fdref/, run
tools/truth_compare.py, copy the comparison into
docs/app-screenshots/truthv/, and index the numeric metrics in
truthv/INDEX.md (one line per app, newest last — the metrics history is
the fidelity trend evidence).

Usage: tools/truth_wave.py <wave-number>
"""
import glob
import os
import re
import subprocess
import sys

def main():
    wave = sys.argv[1]
    assets = sorted(glob.glob(f"docs/app-screenshots/assets/*-wave{wave}-*.png"))
    rows = []
    for cap in assets:
        pkg = os.path.basename(cap).split("-wave")[0]
        ref = os.path.expanduser(f"~/ovelo-work/fdref/{pkg}_1.png")
        if not os.path.exists(ref):
            continue
        out = f"docs/app-screenshots/truthv/{pkg}.png"
        r = subprocess.run(
            ["python3", "tools/truth_compare.py", ref, cap, out],
            capture_output=True, text=True,
        )
        text = (r.stdout + r.stderr).strip()
        m = re.search(r"content_diff=([0-9.]+) ref_coverage=([0-9.]+) cap_coverage=([0-9.]+)", text)
        if not m:
            continue
        rows.append((pkg, *m.groups(), wave))
    if not rows:
        print("no refs for wave", wave)
        return
    with open("docs/app-screenshots/truthv/INDEX.md", "a") as f:
        for pkg, diff, rc, cc, w in rows:
            f.write(f"- {pkg} wave{w}: diff={diff} ref_cov={rc} cap_cov={cc}\n")
    print(f"recorded {len(rows)} truth comparisons for wave{wave}")

if __name__ == "__main__":
    main()
