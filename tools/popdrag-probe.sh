#!/bin/sh
# popdrag-probe.sh — selection-handle drag input-routing probe (cont.824/825).
# Replays the selhandle gate sequence with INPUTDBG+POPDBG+TOUCHDBG on,
# capturing where the swipe DOWN/MOVE/UP events hit-test: whether they reach
# the popup window, and whether they descend into the popup content.
# NOT a gate — analysis probe. Run only when no other window probe is active.
set -e
cd "$(dirname "$0")/.."
/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/k9-popdrag.log}"
printf "14000 tap 221 614\n2500 tap 221 614\n2500 tap 180 250\n2500 tap 180 507\n2500 tap 180 507\n500 waitidle 1200\n300 type hello world\n2000 hold 110 417\n1500 swipe 136 436 100 436\n8000 waitidle 2000\n" > /tmp/k9-popdrag-script.txt
(OVELO_INPUT_SCRIPT=/tmp/k9-popdrag-script.txt \
  OVELO_POPDBG=1 OVELO_INPUTDBG=1 OVELO_TOUCHDBG=1 \
  ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
sleep 240
pkill -f "ovelo run" 2>/dev/null || true
echo "--- input/hit lines around the swipe (136,436):"
grep -iE "inputdbg|touchdbg" "$LOG" | grep -E "136|13[0-9].*43[0-9]|swipe|MOVE|DOWN|UP" | tail -40
echo "--- popdbg lines:"
grep "\[popdbg\]" "$LOG" | tail -20
echo "--- probe done; full log: $LOG"
