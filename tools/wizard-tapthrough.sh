#!/bin/bash
mkdir -p /tmp/wiz2-shots
cat > /tmp/wiz2-script.txt <<'EOF'
4500 tapview Skip
700 tapview SKIP
700 tapview NEXT
700 tapview NEXT
700 tapview NEXT
700 tapview CONTINUE
700 tapview Continue
700 tapview Weiter
700 tapview WEITER
700 tapview Überspringen
700 tapview Get started
700 tapview GET STARTED
700 tapview Got it
700 tapview Later
700 tapview Allow
700 tapview ALLOW
700 tapview While using the app
700 tapview OK
700 tapview Yes
700 tapview yes
700 tapview NEXT
700 tapview NEXT
700 tapview CONTINUE
1200 tap 355 740
1200 tap 355 740
1200 tap 200 740
EOF
while read p; do
  [ -z "$p" ] && continue
  OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/wiz2-script.txt /Users/devin/repos/ovelo/target/release/ovelo run "$p" > /tmp/wiz2-run-$p.log 2>&1 &
  PID=$!
  sleep 30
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
    screencapture -l"$WID" -o -x /tmp/wiz2-shots/$p.png 2>/dev/null
  fi
  kill -9 $PID 2>/dev/null
  echo "$p wid=$WID done"
  wait $PID 2>/dev/null
done < /tmp/wizlist2.txt
echo WIZ2-DONE
