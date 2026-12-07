#!/bin/bash
# boot-census.sh — cold-boot each canonical app with MCOUNT+STUBDBG and
# mine the implementable census surface (cont.513). stderr-only mining:
# no window captures, so results are not corrupted by window ordering,
# but run it on an idle machine anyway — concurrent ovelo processes
# skew the interpreter timings.
# Usage: bash tools/boot-census.sh [seconds-per-app]
set -e
cd "$(dirname "$0")/.."
SECS="${1:-75}"
for app in org.tasks me.zhanghai.android.files org.moire.opensudoku org.fossify.calendar org.fossify.voicerecorder com.fsck.k9 org.fossify.notes org.fossify.math; do
  # skip apps not installed
  if ! ls ~/.ovelo/store/apps/${app}@* >/dev/null 2>&1; then continue; fi
  log="/tmp/census-${app}.log"
  pkill -f "ovelo run" 2>/dev/null || true
  sleep 1
  (OVELO_PICKER_CANCEL=1 OVELO_MCOUNT=1 OVELO_STUBDBG=1 ./target/debug/ovelo run "$app" > "$log" 2>&1 &)
  sleep "$SECS"
  pkill -f "ovelo run" 2>/dev/null || true
done
echo "=== stub surface by app (hit count, method) ==="
for log in /tmp/census-*.log; do
  echo "--- $log"
  grep -a "^\[stub\]" "$log" 2>/dev/null | sed 's/args=.*//;s/ -> / /' | sort | uniq -c | sort -rn | head -6 | cut -c1-120
done
echo "=== hottest non-intrinsic methods by app ==="
for log in /tmp/census-*.log; do
  echo "--- $log"
  grep -a "\[mcount\]" "$log" 2>/dev/null | sort -k2 -rn | head -8 | cut -c1-120
done
