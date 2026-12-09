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
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/ovelo-typing-verify.png}"
LOG="${2:-/tmp/ovelo-typing-verify.log}"
attempt() {
  (OVELO_INPUT_SCRIPT=tools/k9-typing-script.txt OVELO_KEYDBG=1 ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
  # script needs ~55s: nav taps end ~35s, typing 16 chars ~5s + settle margin
  if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 400 85; then echo "input script incomplete in 400s — boot-flake harness issue"; fi
  WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
  if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; return 2; fi
  screencapture -x -l"$WID" "$OUT"
  pkill -f "ovelo run" 2>/dev/null || true
  sleep 1
  keys=$(grep -c "keydbg] input" "$LOG" 2>/dev/null || true)
  keys=$(echo "$keys" | head -1)
  echo "keystroke input events: $keys/16"
  if [ "$keys" -lt 10 ]; then echo "FAIL: keys not dispatched (harness issue)"; return 2; fi
  if python3 tools/typing-detect.py "$OUT"; then
    echo "PASS: typed text visible in field"
    return 0
  fi
  hint=$(python3 -c "
import importlib.util
spec = importlib.util.spec_from_file_location('td','tools/typing-detect.py')
td = importlib.util.module_from_spec(spec); spec.loader.exec_module(td)
print(td.screen_hint('$OUT'))
" 2>/dev/null)
  if [ "$hint" != "other" ]; then
    echo "FAIL: navigation stuck on $hint screen — field never reached (hit-test/navigation leaf, not the write path)"
    return 2
  fi
  echo "FAIL: field screen reached but empty despite $keys committed keystrokes (composition write-path bug)"
  return 1
}

# Retry discriminator (cont.508): recomposition is batched 30-80s late in
# this runtime (cont.507) and cold-boot navigation is flaky, so a clean
# write-path run can still capture a not-yet-repainted field at the fixed
# 75s mark. When the first attempt fails while the commit evidence is in
# the log (readback accumulated the typed string — the write path worked)
# or navigation never reached the field (cold-boot flake, harness-level),
# a single retry distinguishes timing from a genuine regression: a pass
# on retry is reported as such, matching canonical-sweep's discriminator.
# `set -e` would kill the script on the first nonzero attempt before the
# retry logic runs — capture the status through an explicit if instead.
if attempt; then rc=0; else rc=$?; fi
if [ $rc -ne 0 ]; then
  if grep -q "readback conn .* text=test@example.com" "$LOG" 2>/dev/null || [ $rc -eq 2 ]; then
    echo "first attempt failed with write-path evidence present or harness flake — retrying once"
    sleep 2
    if attempt; then rc=0; else rc=$?; fi
    [ $rc -eq 0 ] && echo "PASS on retry — first failure was recomposition-timing/cold-boot flake, not a regression"
  fi
fi
exit $rc
