#!/usr/bin/env python3
"""wave-finish: record a completed census wave into the regression record.

- Copies the wave's notable captures (top-density renders and any
  regression suspects flagged by census_baseline.py) into
  docs/app-screenshots/assets/ with the current git hash in the name.
- Appends rows to the index in docs/app-screenshots/README.md.

Usage: tools/wave_finish.py <wave-number>
"""
import os
import re
import shutil
import subprocess
import sys


def load_wave(path):
    rows = {}
    for line in open(path):
        parts = line.split()
        if len(parts) == 2 and parts[1].lstrip("-").isdigit():
            rows[parts[0]] = int(parts[1])
    return rows


def main():
    wave = sys.argv[1]
    txt = f"/tmp/census{wave}.txt"
    rows = load_wave(txt)
    git_hash = subprocess.run(
        ["git", "rev-parse", "--short", "HEAD"], capture_output=True, text=True
    ).stdout.strip()
    date = subprocess.run(
        ["date", "+%Y-%m-%d"], capture_output=True, text=True
    ).stdout.strip()

    # top 3 density + regression suspects vs baseline
    baseline = {}
    import glob

    for f in sorted(
        set(glob.glob("docs/app-screenshots/census*.txt")) | set(glob.glob("/tmp/census*.txt"))
    ):
        base = os.path.basename(f)
        if "list" in base or "done" in base:
            continue
        for pkg, n in load_wave(f).items():
            baseline[pkg] = max(baseline.get(pkg, 0), n)

    suspects = [
        (pkg, baseline[pkg], n)
        for pkg, n in rows.items()
        if baseline.get(pkg, 0) > 100 and (n == 0 or n < baseline[pkg] * 0.4)
    ]
    top = sorted(rows.items(), key=lambda kv: -kv[1])[:3]

    entries = []
    os.makedirs("docs/app-screenshots/assets", exist_ok=True)
    for pkg, n in top:
        src = f"/tmp/c{wave}-{pkg}.png"
        if os.path.exists(src) and n > 400:
            dst = f"assets/{pkg}-wave{wave}-{git_hash}.png"
            shutil.copy(src, f"docs/app-screenshots/{dst}")
            entries.append((pkg, date, git_hash, f"dense {n} colors ({dst})"))
    for pkg, b, n in suspects:
        src = f"/tmp/c{wave}-{pkg}.png"
        if os.path.exists(src):
            dst = f"assets/{pkg}-wave{wave}-{git_hash}-regressed.png"
            shutil.copy(src, f"docs/app-screenshots/{dst}")
            entries.append(
                (pkg, date, git_hash, f"REGRESSION SUSPECT: best {b} -> {n} ({dst})")
            )

    if entries:
        with open("docs/app-screenshots/README.md", "a") as f:
            for pkg, d, h, state in entries:
                f.write(f"| `{pkg}` | {d} | `{h}` | {state} |\n")
        print(f"recorded {len(entries)} entries at {git_hash}")
    else:
        print("nothing notable")


if __name__ == "__main__":
    main()
    try:
        subprocess.run(["python3", "tools/truth_wave.py", sys.argv[1]], timeout=600)
    except Exception:
        pass
