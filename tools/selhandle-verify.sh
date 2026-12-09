#!/bin/sh
# selhandle-verify.sh — selection-handle drag regression gate (cont.811).
# Types "hello world" into the K-9 email field, long-presses inside
# "world" (selects the word — see longpress-verify.sh), drags the END
# selection handle left by ~2 chars with a swipe, types X, verifies via
# OCR that the render is "hello Xld" (only the shrunken selection
# replaced) rather than "hello X" (whole word — drag never grabbed the
# handle). Handle coordinates are calibrated guesses — see cont.811 for
# the calibration capture procedure.
# exit 0 = drag shrank selection; exit 1 = broken; exit 2 = harness/nav issue
set -e
cd "$(dirname "$0")/.."
/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-selhandle-verify.png}"
LOG="${2:-/tmp/k9-selhandle-verify.log}"
# Handle coordinates below are first-pass guesses pending the calibration
# capture: the end-of-"world" handle is expected just below the text line
# measured end-handle frame (124,424)-(149,449) center (136,436) (popanchor probe, cont.824); the drag pulls it left ~36px.
printf "14000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n3000 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type hello world\n2000 hold 110 417\n1500 swipe 136 436 100 436\n1500 type X\n3000 waitidle 1500\n" > /tmp/k9-selhandle-verify-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-selhandle-verify-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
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
python3 tools/selhandle-detect.py "$OUT"
