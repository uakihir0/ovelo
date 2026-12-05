#!/bin/bash
# usage: typing-bisect-step.sh <commit> — builds the commit, runs the K-9
# typing probe, prints GOOD/BAD with the detector score. Returns 0=GOOD 1=BAD.
set -e
cd /Users/devin/ovelo-merge
COMMIT="$1"
git checkout -q "$COMMIT" 2>/dev/null
# typing-detect.py is untracked so it survives the checkout; restore it and
# the runner if a commit predates tools/ — untracked files are untouched.
cargo build -p ovelo-cli 2>/tmp/bisect-build.err || { echo "BUILD_FAIL"; cat /tmp/bisect-build.err | grep -E "^error" | head -3; exit 2; }
pkill -f "ovelo run" 2>/dev/null; sleep 1
(OVELO_INPUT_SCRIPT=/tmp/k9bisect-script.txt ./target/debug/ovelo run com.fsck.k9 > /tmp/bisect-run.log 2>&1 &)
sleep 85
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
if [ -n "$WID" ]; then screencapture -x -l"$WID" /tmp/bisect-cap.png; fi
pkill -f "ovelo run" 2>/dev/null
if [ ! -f /tmp/bisect-cap.png ]; then echo "NO_CAPTURE"; exit 2; fi
SCORE=$(python3 tools/typing-detect.py /tmp/bisect-cap.png 2>/dev/null || true)
echo "score=$SCORE commit=$COMMIT"
if [ "${SCORE:-0}" -ge 20 ] 2>/dev/null; then echo GOOD; exit 0; else echo BAD; exit 1; fi
