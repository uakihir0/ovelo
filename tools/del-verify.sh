#!/bin/sh
# del-verify.sh — compose DELETE regression gate (cont.362).
# Types "aaaaaaaa" into the K-9 email field, deletes 4 chars, verifies the
# surviving render is exactly the left quartet (tools/del-detect.py).
# exit 0 = precise deletion; exit 1 = wipe/undeleted/imprecise; exit 2 = harness/nav issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/k9-del-verify.png}"
LOG="${2:-/tmp/k9-del-verify.log}"
printf "14000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n7000 tap 221 614\n7000 tap 180 250\n3000 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type aaaaaaaa\n400 key del\n200 key del\n200 key del\n200 key del\n300 waitidle 800\n" > /tmp/k9-del-verify-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-del-verify-script.txt ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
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
python3 tools/del-detect.py "$OUT"
