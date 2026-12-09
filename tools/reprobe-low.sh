#!/bin/bash
# reprobe-low.sh — standalone 25s reprobe of rf captures that look starved (<150 colors).
# contention in the 3-lane refresh makes low color counts false negatives;
# this pass replaces them with trustworthy standalone captures.
cd ~/ovelo-work/caps
out=/tmp/reprobe-low.txt
: > "$out"
for f in rf_*.png; do
  pkg="${f#rf_}"; pkg="${pkg%.png}"
  colors=$(python3 -c "
from PIL import Image
try:
    im=Image.open('$f').convert('RGB').resize((90,195))
    print(len(set(im.getdata())))
except: print(0)" 2>/dev/null)
  if [ "$colors" -lt 150 ] 2>/dev/null; then
    echo "$pkg" >> "$out"
  fi
done
echo "low-color candidates: $(wc -l < $out | tr -d ' ')"
# probe them one at a time, standalone
cp /Users/devin/repos/ovelo/target/release/ovelo /tmp/cmptrun2
cd /tmp
while read -r pkg; do
  [ -z "$pkg" ] && continue
  pkill -x cmptrun2 2>/dev/null; sleep 1
  OVELO_PICKER_CANCEL=1 ./cmptrun2 run "$pkg" > /dev/null 2>&1 &
  sleep 25
  wid=$(swift ~/ovelo-work/listwin2.swift 2>/dev/null | awk '$1=="cmptrun2" {print $2; exit}')
  if [ -n "$wid" ]; then
    screencapture -x -l "$wid" "$HOME/ovelo-work/caps/rf_${pkg}.png" 2>/dev/null
    echo "recaptured $pkg (wid $wid)"
  else
    echo "no-window $pkg"
  fi
  pkill -x cmptrun2 2>/dev/null
done < "$out"
echo REPROBE-DONE
