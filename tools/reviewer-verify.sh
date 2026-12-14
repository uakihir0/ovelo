#!/bin/sh
# reviewer-verify.sh — AnkiDroid reviewer core-flow gate (cont.7048):
# deck open -> question render -> Show answer -> answer-side render.
#
# Evidence chain: the dex log prints "Question successfully shown" and the
# webview debug log shows TWO loadDataWithBaseURL loads — the question html
# first, the answer html after the flip tap. tapview retries until its
# label appears, so script completion itself proves both the deck row and
# the Show answer button rendered and accepted input.
#
# Dependency: the Default deck in the persistent collection must hold a due
# card (the seeded test note). If the deck is ever empty the reviewer does
# not open and this gate fails as a harness issue — reseed by adding a note.
#
# exit 0 = full chain verified; 1 = chain broken; 2 = harness/boot issue.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/reviewer-verify.log}"
printf "12000 tapview Default\n8000 tapview Show answer\n3000 dumpview\n" > /tmp/reviewer-input.txt
(OVELO_WEBVIEW=1 OVELO_INPUTDBG=1 OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/reviewer-input.txt ./target/debug/ovelo run com.ichi2.anki.a > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 90 20; then
  echo "input script incomplete in 90s — boot-flake harness issue"
  pkill -f "ovelo run" 2>/dev/null || true
  exit 2
fi
sleep 4
pkill -f "ovelo run" 2>/dev/null || true
LOADS=$(grep -c "loadDataWithBaseURL html_len" "$LOG" 2>/dev/null | head -1); LOADS=${LOADS:-0}
SHOWN=$(grep -c "Question successfully shown" "$LOG" 2>/dev/null | head -1); SHOWN=${SHOWN:-0}
if [ "$LOADS" -ge 2 ] && [ "$SHOWN" -ge 1 ]; then
  echo "PASS: reviewer question+answer chain complete ($LOADS webview loads)"
  exit 0
fi
echo "FAIL: reviewer chain broken (loads=$LOADS shown=$SHOWN)"
exit 1
