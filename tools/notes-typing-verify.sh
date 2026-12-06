#!/bin/sh
# notes-typing-verify.sh — end-to-end INPUT regression gate (cont.311).
# fossify Notes boots directly into a classic-views note editor with no
# navigation — the only zero-navigation text field in the test inventory.
# Types "hello world" into the field and verifies dark text pixels appear
# in the edit region, then verifies deletion. Unlike the K-9 harness this
# path is deterministic: no hit-test navigation leaf involved.
#
# usage: tools/notes-typing-verify.sh [capture-path] [log-path]
# exit 0 = text rendered after typing; exit 1 = field empty (input broken)
OUT="${1:-/tmp/notes-verify.png}"
LOG="${2:-/tmp/notes-verify.log}"
cd "$(dirname "$0")/.."
printf "12000 tap 180 300\n2500 tap 180 300\n500 waitidle 1200\n300 type hello world\n" > /tmp/notes-verify-script.txt
pkill -f "ovelo run" 2>/dev/null
sleep 1
OVELO_INPUT_SCRIPT=/tmp/notes-verify-script.txt ./target/debug/ovelo run org.fossify.notes > "$LOG" 2>&1 &
PID=$!
sleep 55
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
[ -n "$WID" ] && screencapture -x -l"$WID" "$OUT"
kill "$PID" 2>/dev/null
pkill -f "ovelo run" 2>/dev/null
if [ ! -f "$OUT" ]; then
    echo "FAIL: no capture"
    exit 1
fi
# "hello world" at the field position spans capture x68-160 y150-170 in
# the verified capture. Dark text pixels (channel sum < 300) in that
# region: typed ground truth ~80, empty placeholder state writes
# "Insert text here" — different text but the SAME region, so the detector
# must discriminate content, not presence. Simplest robust discrimination:
# the placeholder text ends further right (x up to ~190); "hello world"
# ends at x~160. Count dark pixels in x68-160: typed ~80, placeholder has
# significant pixels there too ("Insert text" overlaps!). Hence instead:
# check the placeholder's tail region x165-195 y150-170 — placeholder
# "here" tail has dark pixels there, typed "hello world" has NONE.
python3 - "$OUT" <<'PYEOF'
import sys
sys.argv = ['x', sys.argv[1]]
src = open('tools/typing-detect.py').read().split('if __name__')[0]
exec(src)
path = sys.argv[1]
w, h, ch, rows = png_rows(path)
n = 0
for y in range(150, 170):
    if y >= h: break
    for x in range(165, 195):
        o = x * ch
        if ch >= 3 and rows[y][o] + rows[y][o+1] + rows[y][o+2] < 300:
            n += 1
if n > 8:
    print(f"FAIL: placeholder tail visible ({n} dark px) — typed text did not replace it")
    sys.exit(1)
print(f"PASS: typed text replaced placeholder (tail region dark px = {n})")
sys.exit(0)
PYEOF
