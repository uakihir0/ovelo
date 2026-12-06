#!/bin/bash
# Deterministic K-9 typing verification (failing-first regression harness).
# Runs the scripted onboarding navigation + email-field typing sequence,
# captures the window, and asserts the typed text is visible in the field.
# Currently FAILS — the composition-state write path bug (compat.md
# cont.240-251): writes accumulate session-locally but never reach
# composition state. Once fixed, this script exits 0.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/ovelo-typing-verify.png}"
LOG="${2:-/tmp/ovelo-typing-verify.log}"
(OVELO_INPUT_SCRIPT=tools/k9-typing-script.txt OVELO_KEYDBG=1 ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
# script needs ~55s: nav taps end ~35s, typing 16 chars ~5s + settle margin
sleep 75
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
keys=$(grep -c "keydbg] input" "$LOG" 2>/dev/null || true)
keys=$(echo "$keys" | head -1)
echo "keystroke input events: $keys/16"
if [ "$keys" -lt 10 ]; then echo "FAIL: keys not dispatched (harness issue)"; exit 2; fi
if python3 tools/typing-detect.py "$OUT"; then
  echo "PASS: typed text visible in field"
  exit 0
else
  hint=$(python3 -c "
import importlib.util
spec = importlib.util.spec_from_file_location('td','tools/typing-detect.py')
td = importlib.util.module_from_spec(spec); spec.loader.exec_module(td)
print(td.screen_hint('$OUT'))
" 2>/dev/null)
  if [ "$hint" != "other" ]; then
    echo "FAIL: navigation stuck on $hint screen — field never reached (hit-test/navigation leaf, not the write path)"
    exit 2
  fi
  echo "FAIL: field screen reached but empty despite $keys committed keystrokes (composition write-path bug)"
  exit 1
fi
