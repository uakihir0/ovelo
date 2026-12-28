#!/bin/bash
# PID-exact parallel sweep v2: no timeout wrapper — direct child IS ovelo.
mkdir -p ${WVSHOTS:-/tmp/psw-shots}
> ${WVOUT:-/tmp/psw-results.txt}
while read p; do
  [ -z "$p" ] && continue
  OVELO_PICKER_CANCEL=1 /Users/devin/repos/ovelo/target/release/ovelo run "$p" > /tmp/psw-run-$p.log 2>&1 &
  PID=$!
  sleep 13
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
  if [ -n "$WID" ]; then
    screencapture -l"$WID" -o -x ${WVSHOTS:-/tmp/psw-shots}/$p.png 2>/dev/null
  fi
  sleep 1
  kill -9 $PID 2>/dev/null
  qc=$(/usr/bin/python3 -c "
from PIL import Image
try:
    im = Image.open('${WVSHOTS:-/tmp/psw-shots}/$p.png')
    print(len(im.convert('RGB').getcolors(1000000) or []))
except Exception as e: print(0)" 2>/dev/null)
  echo "$p wid=$WID qcolors=$qc" >> ${WVOUT:-/tmp/psw-results.txt}
  wait $PID 2>/dev/null
done < ${WVLIST}
echo WV-SWEEP-DONE >> ${WVOUT:-/tmp/psw-results.txt}
