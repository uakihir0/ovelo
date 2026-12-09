#!/bin/sh
# dpad-verify.sh — compose DPAD caret-movement regression gate (cont.745).
# Types "abcdef" into the K-9 email field, moves the caret two left with
# KEYCODE_DPAD_LEFT x2 (2000ms gaps — hard-key timing rule), types X, and
# asserts via Vision OCR that the render is exactly "abcdXef"
# (tools/dpad-detect.py).
# exit 0 = caret moved and insertion precise; exit 1 = broken; exit 2 = harness/nav issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-dpad-verify.png}"
LOG="${2:-/tmp/k9-dpad-verify.log}"
printf "14000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n3000 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type abcdef\n2000 key 21\n2000 key 21\n2000 type X\n3000 waitidle 1500\n" > /tmp/k9-dpad-verify-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-dpad-verify-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 400 85; then echo "input script incomplete in 400s — boot-flake harness issue"; fi
WID=""
for i in 1 2 3 4 5 6; do
  WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
  [ -n "$WID" ] && break
  sleep 4
done
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
python3 tools/dpad-detect.py "$OUT"
