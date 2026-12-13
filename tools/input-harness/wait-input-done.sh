#!/bin/bash
# wait-input-done.sh — poll a gate log until the input script's events
# have all fired (or a hard cap elapses), then wait a fixed settle
# margin for the delayed recomposition to paint (cont.507: batches land
# 30-80s late). Replaces the fixed sleep in editing gates: boot cost
# varies 106-240s+ with machine load, so fixed windows both waste time
# on fast boots and flake on slow ones. With polling, the capture happens
# ~settle after the last input event regardless of boot variance.
#
# usage: wait-input-done.sh <logfile> <pattern> <target-count> <cap-seconds> [settle-seconds]
# example: wait-input-done.sh "$LOG" 'keydbg] input' 16 330 75
#
# exit 0 when the target count was reached, 1 when the cap elapsed
# (caller treats cap as harness flake, same as before).
log="$1"
pattern="$2"
target="$3"
cap="${4:-330}"
settle="${5:-75}"
deadline=$((SECONDS + cap))
while [ $SECONDS -lt $deadline ]; do
  # fail-fast: if no ovelo process is alive the input events can never
  # fire — waiting out the full cap is pure waste (gate r11/r13 hangs:
  # guest crashed at boot, harness sat the entire cap+settle per gate).
  if ! pgrep -x ovelo >/dev/null 2>&1; then
    # grace: the process may not have spawned yet at gate start — only
    # treat absence as fatal once some input lines already exist or the
    # log itself shows process output.
    if [ -s "$log" ]; then
      echo "wait-input-done: no ovelo process alive — aborting wait" >&2
      exit 1
    fi
  fi
  n=$(grep -c "$pattern" "$log" 2>/dev/null || echo 0)
  n=$(echo "$n" | head -1 | tr -d '[:space:]')
  [ -z "$n" ] && n=0
  if [ "$n" -ge "$target" ]; then
    sleep "$settle"
    exit 0
  fi
  sleep 3
done
exit 1
