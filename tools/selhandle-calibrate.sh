#!/bin/sh
# selhandle-calibrate.sh — one-off calibration capture: boots K-9, types
# "hello world", long-presses "world", then idles so the selection and
# its handles are on screen, and captures. Inspect the PNG to read off
# the actual handle coordinates for selhandle-verify.sh.
set -e
cd "$(dirname "$0")/.."
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-selhandle-calib.png}"
LOG="${2:-/tmp/k9-selhandle-calib.log}"
printf "14000 tap 221 614\n2500 tap 221 614\n2500 tap 180 250\n2500 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type hello world\n2000 skey 21\n2000 skey 21\n2000 skey 21\n2000 skey 21\n2000 skey 21\n4000 waitidle 1500\n" > /tmp/k9-selhandle-calib-script.txt
(OVELO_POPDBG=1 OVELO_INPUTDBG=1 OVELO_TOUCHDBG=1 OVELO_INPUT_SCRIPT=/tmp/k9-selhandle-calib-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
sleep 200
WID=""
for i in 1 2 3 4 5 6; do
  WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
  [ -n "$WID" ] && break
  sleep 4
done
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
echo "calibration capture at $OUT"
