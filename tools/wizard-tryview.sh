#!/bin/bash
# wizard/consent tap-through harness (tryview generation).
# Reads a pkg list from /tmp/wizlist6.txt (one package per line), boots each
# with OVELO_INPUT_SCRIPT firing the full needle vocabulary as fire-once
# tryview taps (no retry-stall), then captures the host window after settle.
# Requires the meta=200 tryview support in ovelo-cli (cont.10544d).
mkdir -p /tmp/wiz6-shots
/usr/bin/python3 - <<'PYEOF'
needles=['Start','Next','Continue','Skip','Get started','I understand','Got it','Allow','Agree','I Agree','Accept','Save','Decline','Finish','Done','OK','Proceed','Understood','AGREE AND CONTINUE','Later','Yes','Grant','Close']
lines=[]
t=7000
for round in range(3):
    for n in needles:
        lines.append(f"{t} tryview {n}")
        t=260
lines.append(f"{t} tap 370 520")
lines.append("300 tap 370 560")
lines.append("300 tap 370 480")
lines.append("300 swipe 330 400 60 400")
lines.append("400 swipe 330 400 60 400")
lines.append("400 tap 370 520")
lines.append("30000 shot /tmp/wiz6-self.png")
open('/tmp/wiz6-script.txt','w').write('\n'.join(lines)+'\n')
PYEOF
while read p; do
  [ -z "$p" ] && continue
  OVELO_PICKER_CANCEL=1 OVELO_INPUTDBG=1 OVELO_INPUT_SCRIPT=/tmp/wiz6-script.txt /Users/devin/repos/ovelo/target/release/ovelo run "$p" > /tmp/wiz6-run-$p.log 2>&1 &
  PID=$!
  sleep 62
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
  [ -n "$WID" ] && screencapture -l"$WID" -o -x /tmp/wiz6-shots/$p.png 2>/dev/null
  echo "$p wid=$WID done"
  kill -9 $PID 2>/dev/null
  wait $PID 2>/dev/null
done < /tmp/wizlist6.txt
echo WIZ6-DONE
