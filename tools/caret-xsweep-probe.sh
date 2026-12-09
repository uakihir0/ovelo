#!/bin/sh
# caret-xsweep-probe — one boot, five tap x-positions with distinct
# marker letters. Final text reveals the x-to-offset mapping empirically.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-xsweep.png}"
LOG="${2:-/tmp/k9-xsweep.log}"
printf "14000 tap 221 614\n2500 tap 221 614\n2500 tap 180 250\n2500 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type hello world\n2500 tap 80 417\n800 type A\n1500 tap 90 417\n800 type B\n1500 tap 100 417\n800 type C\n1500 tap 110 417\n800 type D\n1500 tap 120 417\n800 type E\n3000 waitidle 1500\n" > /tmp/k9-xsweep-script.txt
(OVELO_TEXTMEAS=1 OVELO_INPUTDBG=1 OVELO_INPUT_SCRIPT=/tmp/k9-xsweep-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
sleep 100
WID=""
for i in 1 2 3 4 5 6; do
  WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
  [ -n "$WID" ] && break
  sleep 4
done
if [ -z "$WID" ]; then echo "FAIL: no window"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null
tools/input-harness/ocr-bin "$OUT" 2>/dev/null | grep -iE 'hello' | head -2
