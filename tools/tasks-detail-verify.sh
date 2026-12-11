#!/bin/sh
# tasks-detail-verify.sh — tasks.org compose detail-navigation probe.
# Requires the local tasks.org store to contain the seeded "Write report"
# task (the same data-dependent fixture used by the manual investigations).
# exit 0 = row tap recomposes into the detail editor; 1 = no detail;
# exit 2 = harness/navigation issue.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/tasks-detail-verify.png}"
LOG="${2:-/tmp/tasks-detail-verify.log}"
printf "120000 tapview Write report\n10000 waitidle 1500\n" > /tmp/tasks-detail-input.txt
(OVELO_INPUTDBG=1 OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/tasks-detail-input.txt ./target/debug/ovelo run org.tasks > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 170 20; then
  echo "input script incomplete in 170s — boot-flake harness issue"
  pkill -f "ovelo run" 2>/dev/null || true
  exit 2
fi
WID=""
for i in 1 2 3 4 5 6; do
  WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
  [ -n "$WID" ] && break
  sleep 3
done
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
if ! grep -q 'tapview "Write report"' "$LOG" 2>/dev/null; then
  echo "FAIL: semantic row tap never resolved (fixture/store or harness issue)"
  exit 2
fi
python3 tools/tasks-detail-detect.py "$OUT"
