#!/bin/bash
# truth_capture.sh <package> — capture an ovelo render of <package> and,
# when an F-Droid reference exists in docs/app-screenshots/references/,
# build the side-by-side truth comparison. Prints the color counts.
# NEVER run while a census wave is active (probe collision).
set -e
cd "$(dirname "$0")/.."
PKG="$1"
SHORT=$(echo "$PKG" | sed 's/.*\.//')
[ -z "$PKG" ] && { echo "usage: truth_capture.sh <package>"; exit 1; }
pkill -9 -x ovelo 2>/dev/null; sleep 1
(timeout 16 env OVELO_PICKER_CANCEL=1 ./target/release/ovelo run "$PKG" >/tmp/tc-$SHORT.txt 2>&1 &)
sleep 11
WID=$(swift ~/ovelo-work/listwin.swift 2>/dev/null | awk '$1=="ovelo" {print $2; exit}')
if [ -z "$WID" ]; then echo "no window"; pkill -9 -x ovelo 2>/dev/null; exit 1; fi
CAP=/tmp/cap-$SHORT.png
screencapture -x -l "$WID" "$CAP"
pkill -9 -x ovelo 2>/dev/null
REF=""
for ext in png jpg; do
  [ -f "docs/app-screenshots/references/$PKG-1.$ext" ] && REF="docs/app-screenshots/references/$PKG-1.$ext"
  # legacy short-name layout fallback (pre-collision-fix harvests)
  [ -z "$REF" ] && [ -f "docs/app-screenshots/references/$SHORT-1.$ext" ] && REF="docs/app-screenshots/references/$SHORT-1.$ext"
done
if [ -n "$REF" ]; then
  OUT="/tmp/compare-$SHORT.png"
  python3 tools/truth_compare.py "$REF" "$CAP" "$OUT"
  echo "compare: $OUT"
else
  echo "no reference for $SHORT — capture only: $CAP"
  python3 -c "
from PIL import Image
im = Image.open('$CAP').convert('RGB')
print('cap_colors=' + str(len(set(im.getdata()))))"
fi
