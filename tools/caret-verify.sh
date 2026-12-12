#!/bin/sh
# caret-verify.sh — compose caret placement regression gate (cont.743).
# Types "hello world" into the K-9 email field, taps mid-text at the
# post-relayout position (105,340 — the field relayouts -91px on first
# keystroke, cont.718), types X, and asserts via Vision OCR that the
# render is exactly "hello woXld" (tools/caret-detect.py).
# Fixed-cadence script (no waitidle): a focused compose field blinks the
# caret forever, so frame generation never goes idle and waitidle deadlocks
# the script (cont.949 spin cost makes quiet windows impossible here).
# exit 0 = caret moved and insertion at offset 8; exit 1 = misplacement/drop; exit 2 = harness/nav issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-caret-verify.png}"
LOG="${2:-/tmp/k9-caret-verify.log}"
printf "14000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n3000 tap 180 507\n2500 tap 180 507\n4000 type hello world\n2500 tap 100 417\n1500 type X\n" > /tmp/k9-caret-verify-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-caret-verify-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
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
python3 tools/caret-detect.py "$OUT"
