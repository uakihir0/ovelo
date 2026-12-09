#!/bin/sh
# popanchor-probe.sh — popup internal-placement probe (cont.823).
# Long-press selects "world" in the K-9 email field with popup + method
# tracing on, capturing: (a) popdbg rescue-measure / xy-translate lines
# per popup root, (b) position-provider and text-layout coordinate method
# executions in dex. Discriminates the cont.823 hypotheses: if the
# position-provider calculations fire with non-zero anchors the placement
# logic runs and the leaf is downstream; zeros or silence isolate the
# anchor computation itself.
# NOT a gate — analysis probe. Run only when no other window probe is active.
set -e
cd "$(dirname "$0")/.."
/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/k9-popanchor.log}"
# nav identical to longpress-verify through the hold, then dwell 20s idle
# so late recomposition/layout passes still land in the capture window.
printf "14000 tap 221 614\n2500 tap 221 614\n2500 tap 180 250\n2500 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type hello world\n2000 hold 110 417\n20000 waitidle 2000\n" > /tmp/k9-popanchor-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-popanchor-script.txt \
  OVELO_POPDBG=1 \
  OVELO_METHDBG="calculatePosition,updatePosition,providePopupBounds,getBoundingBox,getCursorRect,getHorizontalPosition,SelectionHandle,HandlePopup" \
  ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
sleep 240
pkill -f "ovelo run" 2>/dev/null || true
echo "--- popdbg lines:"
grep "\[popdbg\]" "$LOG" | head -40
echo "--- position/coordinate method hits:"
grep -iE "calculatePosition|updatePosition|providePopupBounds|getBoundingBox|getCursorRect|getHorizontalPosition|SelectionHandle|HandlePopup" "$LOG" | grep -v popdbg | head -40
echo "--- probe done; full log: $LOG"
