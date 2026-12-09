#!/usr/bin/env python3
"""coverage_table.py — regenerate docs/coverage-table.md from census-wave
captures (/tmp/c<N>-<pkg>.png, /tmp/cap-<pkg>.png) and the F-Droid reference
screenshots in docs/app-screenshots/references/.

For each package with both a capture and a reference, runs
tools/truth_compare.py and ranks by coverage_ratio (cap/ref). See
docs/investigating.md cont.978-979 for metric semantics and caveats.
"""
import subprocess, os, re, glob, sys

def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    os.chdir(root)
    refs = {}
    refdir = 'docs/app-screenshots/references'
    for fn in os.listdir(refdir):
        m = re.match(r'(.+)-1\.(png|jpg)$', fn)
        if m:
            refs[m.group(1)] = os.path.join(refdir, fn)
    caps = {}
    for f in glob.glob('/tmp/c[0-9]*-*.png') + glob.glob('/tmp/cap-*.png'):
        base = os.path.basename(f)[:-4]
        pkg = re.sub(r'^c\d+-|^cap-', '', base)
        caps.setdefault(pkg, f)
    rows = []
    for pkg, ref in sorted(refs.items()):
        cap = caps.get(pkg)
        if not cap:
            continue
        try:
            out = subprocess.run(
                ['python3', 'tools/truth_compare.py', ref, cap, '/tmp/coverage-tmp.png'],
                capture_output=True, text=True, timeout=30).stdout
        except Exception:
            continue
        m = re.search(r'content_diff=([\d.]+) ref_coverage=([\d.]+) cap_coverage=([\d.]+)', out)
        c = re.search(r'ref_colors=(\d+) cap_colors=(\d+)', out)
        if m:
            rcov, ccov = float(m.group(2)), float(m.group(3))
            ratio = ccov / max(rcov, 0.001)
            rows.append((ratio, pkg, m.group(1), m.group(2), m.group(3),
                         c.group(1) if c else '?', c.group(2) if c else '?'))
    rows.sort()
    lines = []
    lines.append(f"{'ratio':>6} {'pkg':<44} {'cdiff':>6} {'refcov':>6} {'capcov':>6} {'refcol':>7} {'capcol':>7}")
    for r in rows:
        lines.append(f"{r[0]:6.2f} {r[1]:<44} {r[2]:>6} {r[3]:>6} {r[4]:>6} {r[5]:>7} {r[6]:>7}")
    lines.append(f"total compared: {len(rows)}")
    body = "\n".join(lines)
    import datetime
    doc = f"""# Quantified fidelity table — coverage_ratio across compared apps

Generated {datetime.date.today().isoformat()} by tools/coverage_table.py from census-wave
captures vs F-Droid reference screenshots. coverage_ratio = cap_coverage / ref_coverage
— the fraction of non-background grid cells in each image. 1.0 means equal structural
density. Caveats: state differences (onboarding vs post-setup, empty vs populated
content) shift the ratio in BOTH directions — ratios >1 can mean duplication defects
OR richer runtime state; ratios <1 can mean missing content OR emptier runtime state.
Human review of the side-by-side comparisons in docs/app-screenshots/assets/ stays
part of the pipeline. Metric semantics: docs/investigating.md cont.978.

```
{body}
```
"""
    open('docs/coverage-table.md', 'w').write(doc)
    print(f"wrote docs/coverage-table.md — {len(rows)} rows")

if __name__ == '__main__':
    main()
