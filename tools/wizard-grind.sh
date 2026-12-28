#!/bin/bash
# wizard-grind — mass tap-through harness (cont.10544s generation).
#
# Evolution of wizard-tryview.sh incorporating the hard-won needle lessons:
#  - dense patient needles (~240ms cadence, 9 rounds): wizard walls are
#    post-tap init time, so needles must keep firing while pages initialize
#    (the Solovyev Calculator++ breakthrough formula)
#  - interleaved webclick needles: hybrid/WebView-rendered wizards are
#    unreachable for host-mirror tryview but clickable via in-page javascript
#    text resolution (the hkTransport breakthrough)
#  - early left-swipes only (rounds 1-3): ViewPager wizards page on swipe,
#    but unrestricted swiping overshoots past the wizard into the app
#  - extended vocabulary split: odd rounds sweep rare needles
#    (Not now / While using the app / ...), even rounds core only, so dense
#    repetition of the high-hit needles is preserved
#
# Usage: wizard-grind.sh <chunkfile> [chunkfile...]
#   chunk files list one package per line; shots land in ~/ovelo-work/grind-shots/
#   and already-captured packages are skipped (restart-safe).
#
# INPUT INJECTION IS GLOBAL: never run this concurrently with any other
# input-injecting probe, and do not open windows while it runs (focus theft).
mkdir -p ~/ovelo-work/grind-shots
/usr/bin/python3 - <<'PYEOF'
lines=[]
t=3500
core_tv=['Next','NEXT','Start','Continue','Skip','Get started','Got it','I understand','Done','Finish','Allow','Agree','Accept','OK']
ext_tv=['Proceed','Enable','Start now','Begin','Later','Not now','No thanks','While using the app','ALLOW','Set up',"Let's go",'Maybe later','Dismiss','Close','Enter','Join','Agree and continue','Accept and continue','Continue without']
core_wc=['Next','Continue','Get started','Skip','Done','Agree','Accept','Start','Got it','Allow']
ext_wc=['ENGLISH','English','OK','Begin']
for rnd in range(9):
    t=max(t,3500+rnd*7800)
    tv = core_tv + (ext_tv if rnd%2==1 else [])
    wc = core_wc + (ext_wc if rnd%2==1 else [])
    for needle in tv:
        lines.append(f'{t} tryview {needle}')
        t+=240
    for needle in wc:
        lines.append(f'{t} webclick {needle}')
        t+=240
    if rnd < 3:
        lines.append(f'{t} swipe 360 500 60 500')
        t+=900
    elif rnd >= 4:
        # corner taps crack icon-only wizard buttons (jmule breakthrough)
        lines.append(f'{t} tap 370 800')
        t+=300
        lines.append(f'{t} tap 205 800')
        t+=300
open('/tmp/grind-script.txt','w').write('\n'.join(lines)+'\n')
PYEOF
for chunk in "$@"; do
  while read p; do
    [ -z "$p" ] && continue
    [ -f "$HOME/ovelo-work/grind-shots/$p.png" ] && continue
    OVELO_INPUTDBG=1 OVELO_INPUT_SCRIPT=/tmp/grind-script.txt /Users/devin/repos/ovelo/target/release/ovelo run "$p" > /tmp/grind-run-$p.log 2>&1 &
    PID=$!
    sleep 88
    WID=$(/opt/homebrew/bin/python3.12 -c "
import Quartz
wl = Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, Quartz.kCGNullWindowID)
best = None
for w in wl:
    if w.get('kCGWindowOwnerPID') == $PID:
        b = w.get('kCGWindowBounds',{})
        area = b.get('Width',0)*b.get('Height',0)
        if area > 10000 and (best is None or area > best[1]):
            best = (w.get('kCGWindowNumber'), area)
print(best[0] if best else '')" 2>/dev/null)
    [ -n "$WID" ] && screencapture -l"$WID" -o -x ~/ovelo-work/grind-shots/$p.png 2>/dev/null
    echo "$p wid=$WID done"
    kill -9 $PID 2>/dev/null
    wait $PID 2>/dev/null
    rm -f /tmp/grind-run-$p.log
  done < "$chunk"
done
echo GRIND-DONE
