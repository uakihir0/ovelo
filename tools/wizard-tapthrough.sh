#!/bin/bash
mkdir -p /tmp/wiz2-shots
cat > /tmp/wiz2-script.txt <<'EOF'
6000 tapview Skip
650 tapview SKIP
650 tapview Next
650 tapview NEXT
650 tapview Next
650 tapview NEXT
650 tapview Continue
650 tapview CONTINUE
650 tapview Continue
650 tapview CONTINUE
650 tapview Weiter
650 tapview WEITER
650 tapview Überspringen
650 tapview Get started
650 tapview GET STARTED
650 tapview Got it
650 tapview Later
650 tapview Allow
650 tapview ALLOW
650 tapview While using the app
650 tapview OK
650 tapview Yes
650 tapview yes
650 tapview Next
650 tapview NEXT
650 tapview Continue
650 tapview CONTINUE
650 tapview Start
650 tapview START
1200 tap 355 740
1200 tap 355 740
1200 tap 200 740
1200 tap 200 100
EOF

while read p; do
  [ -z "$p" ] && continue
  OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/wiz2-script.txt /Users/devin/repos/ovelo/target/release/ovelo run "$p" > /tmp/wiz2-run-$p.log 2>&1 &
  PID=$!
  sleep 38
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
