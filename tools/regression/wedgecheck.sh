#!/bin/bash
# wedge retest battery — quick ground-truth checks for the major wedges.
# run after lane fixes land; reports which wedges are still closed/open.
# 1. async-worker: expreval eval result / quickdic download bytes
# 2. compose input: libresudoku Play button
# 3. board-visual-commit: privacyfriendly2048 tile movement
PROBE=${PROBE:-/tmp/ovelo-probe-fixed}
cd "$(dirname "$0")/../input-harness" 2>/dev/null || cd /Users/devin/repos/ovelo/tools/input-harness

echo "== async-worker (expreval) =="
pkill -f ovelo-probe 2>/dev/null; sleep 1
rm -rf ~/.ovelo/store/apps/com.github.gianlucanitti.expreval@*/data 2>/dev/null
(env OVELO_PICKER_CANCEL=1 $PROBE run com.github.gianlucanitti.expreval >/tmp/wc-exp.log 2>&1 &)
sleep 7
python3 click.py 740 260 2>/dev/null; sleep 0.6
python3 slowtype.py "2+2" >/dev/null 2>&1; sleep 0.5
python3 key.py 36 >/dev/null 2>&1; sleep 4
python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/wc-exp.png'])"
# result row appears below input if wedge open — size heuristic + manual review
echo "capture: /tmp/wc-exp.png ($(stat -f%z /tmp/wc-exp.png)b) — review manually"

echo "== compose input (libresudoku) =="
pkill -f ovelo-probe 2>/dev/null; sleep 1
rm -rf ~/.ovelo/store/apps/com.kaajjo.libresudoku@*/data 2>/dev/null
(env OVELO_PICKER_CANCEL=1 $PROBE run com.kaajjo.libresudoku >/tmp/wc-ls.log 2>&1 &)
sleep 8
python3 click.py 800 685 2>/dev/null; sleep 2.5
python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/wc-ls.png'])"
echo "capture: /tmp/wc-ls.png ($(stat -f%z /tmp/wc-ls.png)b) — board visible = wedge open"
pkill -f ovelo-probe 2>/dev/null
echo "done"
