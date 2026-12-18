#!/bin/bash
# extended wedge battery — automated ground-truth verdicts where possible.
# run after lane fixes land. PROBE env var overrides binary.
PROBE=${PROBE:-/tmp/oveloprobe2}
cd "$(dirname "$0")/../input-harness" 2>/dev/null || cd /Users/devin/repos/ovelo/tools/input-harness

echo "== room-write (rbv filing box) =="
pkill -f ovelo 2>/dev/null; sleep 1
rm -rf ~/.ovelo/store/apps/de.herrmann_engel.rbv@*/data 2>/dev/null
(env OVELO_PICKER_CANCEL=1 $PROBE run de.herrmann_engel.rbv >/tmp/wc-rbv.log 2>&1 &)
sleep 7
python3 click.py 885 160 >/dev/null 2>&1; sleep 1.5   # +
python3 click.py 800 258 >/dev/null 2>&1; sleep 0.8   # name field
python3 slowtype.py "verbs" >/dev/null 2>&1; sleep 0.8
python3 click.py 955 157 >/dev/null 2>&1; sleep 3     # save
D=$(ls -d ~/.ovelo/store/apps/de.herrmann_engel.rbv@*/data 2>/dev/null | head -1)
N=$(sqlite3 "file:$D/files/data/local/ovelo/databases/rbv_db?mode=ro" "SELECT count(*) FROM DB_Pack" 2>/dev/null)
echo "DB_Pack rows: ${N:-err} — $([ "${N:-0}" -gt 0 ] && echo OPEN || echo CLOSED)"

echo "== cordova exec bridge (pendulums) =="
pkill -f ovelo 2>/dev/null; sleep 1
rm -rf ~/.ovelo/store/apps/team.swing.pendulums@*/data 2>/dev/null
(env OVELO_PICKER_CANCEL=1 $PROBE run team.swing.pendulums >/tmp/wc-pd.log 2>&1 &)
sleep 7
python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/wc-pd.png'])"
# error-dialog signature: capture contains 'Application Error' — heuristic via size + manual
echo "capture: /tmp/wc-pd.png ($(stat -f%z /tmp/wc-pd.png)b) — review manually"

echo "== countforme tick =="
pkill -f ovelo 2>/dev/null; sleep 1
rm -rf ~/.ovelo/store/apps/com.al.countforme@*/data 2>/dev/null
(env OVELO_PICKER_CANCEL=1 $PROBE run com.al.countforme >/tmp/wc-cfm.log 2>&1 &)
sleep 7
python3 click.py 800 780 >/dev/null 2>&1; sleep 2  # START
python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/wc-cfm-a.png'])"
sleep 4
python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/wc-cfm-b.png'])"
if cmp -s /tmp/wc-cfm-a.png /tmp/wc-cfm-b.png; then echo "tick: CLOSED (identical frames)"; else echo "tick: possibly OPEN (frames differ — review)"; fi
pkill -f ovelo 2>/dev/null
echo "done"
