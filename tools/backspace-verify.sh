#!/bin/bash
# Deterministic K-9 backspace verification (failing-first regression harness).
# Types test@example.com then sends 5x KEYCODE_DEL; the visible text must
# shrink to test@exampl. Detector: bright columns in the field — full text
# scores 114, deleted text must score in [20, 105]. Currently FAILS: the
# DEL key events reach the view-tree root but no deletion happens
# (compat.md cont.298) — soft-input DEL must route through the input
# connection as deleteSurroundingText, matching the commitText model.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/ovelo-backspace-verify.png}"
LOG="${2:-/tmp/ovelo-backspace-verify.log}"
(OVELO_INPUT_SCRIPT=tools/k9-backspace-script.txt OVELO_KEYDBG=1 ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
sleep 80
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
inputs=$(grep -c "keydbg] input" "$LOG" 2>/dev/null || true)
echo "input events: $inputs"
cols=$(python3 tools/typing-detect.py "$OUT" 2>/dev/null) || true
echo "bright columns: $cols"
if [ -z "$cols" ] || [ "$cols" -lt 20 ]; then
  echo "FAIL: typing itself did not land (harness/navigation issue)"
  exit 2
fi
if [ "$cols" -le 105 ]; then
  echo "PASS: backspace deletion visible in field ($cols columns < 114 full-text)"
  exit 0
else
  echo "FAIL: no deletion despite delivery ($cols columns = full text; edit-op path bug)"
  exit 1
fi
