#!/bin/bash
# Deterministic K-9 backspace verification (failing-first regression harness).
# Types test@example.com then sends 5x KEYCODE_DEL; the visible text must
# shrink to test@exampl. Detector: bright columns in the field — full text
# ends at x247, five deletions move the end to ~x201. PASSES since
# cont.360 (DEL routes through the input connection as
# deleteSurroundingText) + cont.450 (script recalibrated to the y480/x178
# coordinates of cont.311 — the script's stale pre-calibration taps were
# the only remaining failure source).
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
# v2 metric (cont.299-300): rightmost bright x in the text row band
# y406-418 — full text ends at x247, five deletions move the end to ~x201.
rightmost=$(python3 - "$OUT" 2>/dev/null <<'PYEOF'
import sys, importlib.util
spec = importlib.util.spec_from_file_location('td','tools/typing-detect.py')
td = importlib.util.module_from_spec(spec); spec.loader.exec_module(td)
w,h,ch,rows = td.png_rows(sys.argv[1])
best=0
# dual-generation bands (cont.513): post-recomposition text row y390-423,
# pre-recomposition row y494-530 — the layout exists in either state
# depending on whether the delayed recomposition has landed at capture
# time (cont.507). Scanning only the post-recomp rows misread pre-recomp
# frames as harness failures.
for y in [y for y in range(390, 423)] + [y for y in range(494, 530)]:
    if y >= h:
        continue
    for x in range(100, 420):
        o=x*ch
        if ch>=3 and rows[y][o]+rows[y][o+1]+rows[y][o+2]>420:
            best=max(best,x)
print(best)
PYEOF
)
echo "text rightmost x: $rightmost"
if [ -z "$rightmost" ] || [ "$rightmost" -lt 150 ]; then
  echo "FAIL: typing itself did not land (harness/navigation issue)"
  exit 2
fi
if [ "$rightmost" -lt 225 ]; then
  echo "PASS: backspace deletion visible (text ends at x$rightmost < 225; full text x247)"
  exit 0
else
  echo "FAIL: no deletion despite delivery (text still ends at x$rightmost; edit-op path bug)"
  exit 1
fi
