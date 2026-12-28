#!/usr/bin/env python3
"""countinsert.py — batch-insert compat rows.
Reads JSON lines from stdin: {"pkg","name","evidence","caveats","shot"}
Copies shot into docs/app-screenshots/, inserts rows with dense numbering
after the current max, dedupes by normalized name+pkg.
"""
import sys, os, re, json, shutil

REPO = '/Users/devin/repos/ovelo'
txt = open(f'{REPO}/docs/compat.md').read()

def norm(s):
    return re.sub(r'[^a-z0-9]', '', s.lower())

existing_names = set()
existing_pkgs = set()
maxnum = 0
for line in txt.splitlines():
    m = re.match(r'\| ([^|]+) \| [🟢🟡🔴] \| (\d+)', line)
    if m:
        existing_names.add(norm(m.group(1)))
        maxnum = max(maxnum, int(m.group(2)))
    for pm in re.finditer(r'pkg[= ]([a-zA-Z0-9_.]+)', line):
        existing_pkgs.add(pm.group(1).lower())

rows = []
for line in sys.stdin:
    d = json.loads(line)
    if norm(d['name']) in existing_names:
        print(f"SKIP dup-name {d['name']}", file=sys.stderr)
        continue
    if d['pkg'].lower() in existing_pkgs:
        print(f"SKIP dup-pkg {d['pkg']}", file=sys.stderr)
        continue
    # hash-filename dedup: rows whose evidence screenshot carries the pkg
    # sha1 suffix were inserted under possibly different display names —
    # catches cross-name duplicates (the zazen family).
    import hashlib as _hl
    if f"-{_hl.sha1(d['pkg'].encode()).hexdigest()[:9]}.png" in txt:
        print(f"SKIP dup-pkghash {d['pkg']}", file=sys.stderr)
        continue
    maxnum += 1
    import hashlib
    h = hashlib.sha1(d['pkg'].encode()).hexdigest()[:9]
    dst = f"docs/app-screenshots/app-{norm(d['name'])[:20]}-{h}.png"
    src = d['shot']
    if not os.path.exists(src):
        for alt in ['/tmp/psw-shots/', '/tmp/psn-shots/']:
            cand = alt + d['pkg'] + '.png'
            if os.path.exists(cand):
                src = cand
                break
    shutil.copy(src, f'{REPO}/{dst}')
    ev = d['evidence'].strip()
    cav = d.get('caveats', '').strip()
    row = f"| {d['name']} | 🟢 | {maxnum} | {ev}."
    if cav:
        row += f" Caveats: {cav}."
    row += f" Evidence: {dst} pkg={d['pkg']} |"
    rows.append((row, d['name']))
    existing_names.add(norm(d['name']))
    print(f"INSERT {maxnum} {d['name']}", file=sys.stderr)

if rows:
    txt = txt.rstrip('\n') + '\n' + '\n'.join(r for r, _ in rows) + '\n'
    open(f'{REPO}/docs/compat.md', 'w').write(txt)
    print(f"total now {maxnum}", file=sys.stderr)
