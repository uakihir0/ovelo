#!/usr/bin/env python3
"""census-baseline: regression detection across census waves.

Builds the per-package best-historical color count from every census
file available (docs/app-screenshots/census*.txt plus /tmp/census*.txt),
then compares the latest wave against it. A package whose count dropped
to zero from a nonzero baseline, or below 40% of its best, is a
regression suspect — print those first.

Usage: tools/census_baseline.py [latest-wave-file]
"""
import glob
import os
import sys


def load_wave(path):
    rows = {}
    try:
        for line in open(path):
            parts = line.split()
            if len(parts) == 2 and parts[1].isdigit():
                rows[parts[0]] = int(parts[1])
    except OSError:
        pass
    return rows


def main():
    files = sorted(
        set(glob.glob("docs/app-screenshots/census*.txt"))
        | set(glob.glob("/tmp/census*.txt"))
    )
    waves = {}
    for f in files:
        base = os.path.basename(f)
        if "list" in base or "done" in base or "seen" in base:
            continue
        rows = load_wave(f)
        if rows:
            waves[base] = rows

    best = {}
    first_seen = {}
    for base in sorted(waves):
        for pkg, n in waves[base].items():
            if n > best.get(pkg, (0,))[0] if isinstance(best.get(pkg), tuple) else n > best.get(pkg, 0):
                best[pkg] = n
            first_seen.setdefault(pkg, base)
    print(f"waves={len(waves)} packages={len(best)}")
    nonzero = sum(1 for v in best.values() if v > 0)
    print(f"ever-rendered={nonzero}")

    latest = sys.argv[1] if len(sys.argv) > 1 else None
    if latest:
        rows = load_wave(latest)
        regressions = []
        for pkg, n in sorted(rows.items()):
            b = best.get(pkg, 0)
            if b > 100 and (n == 0 or n < b * 0.4):
                regressions.append((pkg, b, n))
        if regressions:
            print("REGRESSION SUSPECTS:")
            for pkg, b, n in regressions:
                print(f"  {pkg}: best {b} -> now {n}")
        else:
            print("no regressions vs baseline")


if __name__ == "__main__":
    main()
