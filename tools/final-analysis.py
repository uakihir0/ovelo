#!/usr/bin/env python3
"""final-analysis.py — recompute strictcompare over all rf captures, print honest summary."""
import os, shutil, sys, statistics
sys.path.insert(0, os.path.expanduser('~/ovelo-work'))
os.chdir(os.path.expanduser('~/ovelo-work'))
import strictcompare

scratch='/tmp/scratch-final'
shutil.rmtree(scratch, ignore_errors=True)
baseline={}
for line in open('/Users/devin/repos/ovelo/docs/app-screenshots/strictcompare-baseline.txt'):
    parts=line.split()
    if len(parts)>=3 and parts[0][0].isdigit():
        try: baseline[parts[2]]=float(parts[0])
        except: pass

rows=[]
nocap=[]
for pkg in baseline:
    f=f'caps/rf_{pkg}.png'
    if not os.path.exists(f):
        nocap.append(pkg); continue
    os.makedirs(f'{scratch}/{pkg}', exist_ok=True)
    shutil.copy(f, f'{scratch}/{pkg}/main.png')
    r=strictcompare.compare(pkg, base=scratch)
    if r: rows.append((pkg, baseline[pkg], r['mean']))

rows.sort(key=lambda x:x[2])
deltas=[n-o for _,o,n in rows]
print(f"compared {len(rows)} / baseline {len(baseline)}  (no capture: {len(nocap)})")
print(f"median delta {statistics.median(deltas):+.1f}  mean {statistics.mean(deltas):+.1f}")
print(f"improved>5: {sum(1 for d in deltas if d<-5)}  regressed>5: {sum(1 for d in deltas if d>5)}")
buckets={'excellent(<30)':0,'good(30-70)':0,'fair(70-130)':0,'poor(130+)':0}
for _,_,n in rows:
    if n<30: buckets['excellent(<30)']+=1
    elif n<70: buckets['good(30-70)']+=1
    elif n<130: buckets['fair(70-130)']+=1
    else: buckets['poor(130+)']+=1
print("fidelity buckets:", buckets)
print("== best 8:")
for p,o,n in rows[:8]: print(f"  {n:5.1f}  {p}")
print("== worst 5:")
for p,o,n in rows[-5:]: print(f"  {n:5.1f}  {p}")
print("== no-capture apps:", ' '.join(nocap[:12]))
