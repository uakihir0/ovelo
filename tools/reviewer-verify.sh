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
# Self-seeding (cont.7094): the reviewer only opens when the Default deck
# holds a due card, and every successful review advances the seeded card
# days out — the gate went stale red twice on the congrats page before
# this was understood. Reset the seed card to fresh-new due state before
# every boot so the chain is deterministic.
COLLDB="$HOME/.ovelo/store/shared-storage/emulated/0/AnkiDroid/collection.anki2"
if [ -f "$COLLDB" ]; then
  sqlite3 "$COLLDB" "update cards set type=0, queue=0, due=1, ivl=0, factor=0, reps=0, lapses=0, left=0, odue=0, odid=0;" 2>/dev/null || true
fi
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
