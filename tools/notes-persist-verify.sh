#!/bin/sh
# notes-persist-verify.sh — end-to-end DATA-PLANE regression gate
# (cont.317/318). Types into the fossify Notes editor, fires the pause
# lifecycle (save-on-pause), kills the app, relaunches with no input,
# and verifies the persisted text renders. Exercises: insertion →
# watcher → room write → host sqlite → fresh-boot read → render.
#
# usage: tools/notes-persist-verify.sh
# exit 0 = persisted text renders after relaunch; exit 1 = broken
cd "$(dirname "$0")/.."
MARK="pwq9"
# reset the note so the marker is unambiguous
rm -f ~/.ovelo/store/apps/org.fossify.notes*/data/files/data/local/ovelo/databases/notes.db* 2>/dev/null
printf "12000 tap 180 300\n2500 tap 180 300\n500 waitidle 1200\n300 type %s\n200 pause\n2500 key 62\n" "$MARK" > /tmp/notes-pw-script.txt
pkill -f "ovelo run" 2>/dev/null
sleep 1
OVELO_INPUT_SCRIPT=/tmp/notes-pw-script.txt ./target/debug/ovelo run org.fossify.notes > /tmp/notes-pw1.log 2>&1 &
PID=$!
sleep 45
kill $PID 2>/dev/null
pkill -f "ovelo run" 2>/dev/null
sleep 2
# host-side fast path: the write must have landed in sqlite
DB=$(echo ~/.ovelo/store/apps/org.fossify.notes*/data/files/data/local/ovelo/databases/notes.db)
if ! sqlite3 "$DB" "select value from notes where instr(value, '$MARK') > 0 limit 1" 2>/dev/null | grep -q "$MARK"; then
    echo "FAIL: marker not in sqlite after pause (write path broken)"
    exit 1
fi
# relaunch and verify the text renders
./target/debug/ovelo run org.fossify.notes > /tmp/notes-pw2.log 2>&1 &
PID=$!
sleep 42
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
[ -n "$WID" ] && screencapture -x -l"$WID" /tmp/notes-pw.png
kill $PID 2>/dev/null
pkill -f "ovelo run" 2>/dev/null
[ -f /tmp/notes-pw.png ] || { echo "FAIL: no relaunch capture"; exit 1; }
# persisted text renders at the same field position as the typing gate:
# non-empty dark pixel presence in x68-160/y150-170 — but the empty-note
# placeholder also writes there. Discriminate by the placeholder tail
# exactly like notes-typing-verify: placeholder tail x165-195 dark px
# 59 vs persisted-content 0 (short marker ends before x165; head-ink positive check guards vacuous passes).
python3 - <<'PYEOF'
import sys
sys.argv = ['x']
src = open('tools/typing-detect.py').read().split('if __name__')[0]
exec(src)
w, h, ch, rows = png_rows('/tmp/notes-pw.png')
def dark(x, y):
    o = x * ch
    return ch >= 3 and rows[y][o] + rows[y][o+1] + rows[y][o+2] < 300

# positive check: the short marker must write ink into x73-95 — without it
# the gate could pass vacuously on a blank render (cont-era harness defect:
# an empty relaunch render scores 0 tail px and false-PASSes).
# the note line sits at y155-168 in the direct-editor restore layout
# and at y185-200 in the tabbed main-view layout — both are legitimate
# renders of the persisted note (measured 2026-12-18: the layout choice
# is restore-path-dependent, not a correctness signal). Scan the union
# band y152-205; the tab strip stays above y150 so it never intrudes,
# and the placeholder tail still lands inside the band in either
# layout, preserving discrimination.
n_head = 0
for y in range(152, 205):
    if y >= h: break
    for x in range(73, 95):
        if dark(x, y):
            n_head += 1
if n_head < 4:
    print(f"FAIL: no text ink at the note line after relaunch ({n_head} dark px) — nothing rendered")
    sys.exit(1)
# tail discrimination: the placeholder tail reaches x165-195; the short
# marker never does.
n = 0
for y in range(152, 205):
    if y >= h: break
    for x in range(165, 195):
        if dark(x, y):
            n += 1
if n > 8:
    print(f"FAIL: placeholder visible after relaunch ({n} dark px) — persisted text did not render")
    sys.exit(1)
print(f"PASS: persisted text renders after relaunch (head px = {n_head}, tail dark px = {n})")
sys.exit(0)
PYEOF
