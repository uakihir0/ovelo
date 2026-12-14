#!/bin/bash
# measure-settle.sh — measure actual input→stable-paint latency for a
# booted app: injects the given input script, then captures every 2s and
# reports how long after the last input event the pixels keep changing.
# Evidence base for trimming wait-input-done's settle margin (cont.6593:
# the 75s default dates to the cont.507 delayed-recomposition era and
# has never been re-measured).
#
# usage: measure-settle.sh <pkg> <input-script> [boot-wait]
pkg="$1"; script="$2"; bootwait="${3:-35}"
cd "$(dirname "$0")/../.."
pkill -x ovelo 2>/dev/null
OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT="$script" ./target/debug/ovelo run "$pkg" > /tmp/settle-measure.log 2>&1 &
sleep "$bootwait"
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
if [ -z "$WID" ]; then echo "no window"; pkill -x ovelo; exit 1; fi
# find the last input event time in wall clock: keydbg lines fire as the
# script runs — instead approximate by watching pixel change timing.
prev=""
lastchange=0
start=$SECONDS
for i in $(seq 1 60); do
  screencapture -x -l"$WID" /tmp/settle-cap.png 2>/dev/null
  h=$(md5 -q /tmp/settle-cap.png)
  if [ "$h" != "$prev" ] && [ -n "$prev" ]; then
    lastchange=$SECONDS
  fi
  prev="$h"
  sleep 2
  # stop early once pixels have been stable for 20s after first change
  if [ $lastchange -gt 0 ] && [ $((SECONDS - lastchange)) -gt 20 ]; then break; fi
done
pkill -x ovelo 2>/dev/null
echo "last pixel change at boot+${lastchange}s (window of measurement ${SECONDS}s)"
