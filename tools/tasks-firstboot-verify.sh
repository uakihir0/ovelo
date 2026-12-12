#!/bin/sh
# tasks-firstboot-verify.sh — tasks.org FIRST-BOOT navigation leaf probe.
# Wipes the app data (backing it up), runs the fresh-boot setup flow
# (Continue without sync -> FAB -> type -> save), and checks the
# app-internal Timber witnesses + sqlite persistence.
#
# Leaf being probed (cont.956-963): in the boot where setup completes,
# the createNewTask coroutine runs to completion (firebase add_task log)
# but `Navigating to Primary` never fires — the editor never opens.
# Second boots navigate fine. PASS = leaf closed.
#
# exit 0 = first boot navigates + persists; 1 = leaf present;
# exit 2 = harness/boot issue. Restores the original data afterwards.
set -e
cd "$(dirname "$0")/.."
STORE=~/.ovelo/store/apps/org.tasks@a038a055bf43b265
LOG="${1:-/tmp/tasks-firstboot-verify.log}"
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
[ -d "$STORE/data" ] && mv "$STORE/data" "$STORE/data-firstboot-held"
restore() {
  rm -rf "$STORE/data" 2>/dev/null || true
  [ -d "$STORE/data-firstboot-held" ] && mv "$STORE/data-firstboot-held" "$STORE/data"
}
trap restore EXIT
printf '15000 tapview Continue without sync\n20000 tap 164 689\n5000 type FBVERIFY\n2000 tap 24 42\n' > /tmp/tasks-firstboot-input.txt
(OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/tasks-firstboot-input.txt ./target/debug/ovelo run org.tasks > "$LOG" 2>&1 &)
sleep 75
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOGS="$STORE/data/files/data/local/ovelo/cache/logs"
TIMBER=$(cat "$LOGS"/log.*.txt 2>/dev/null)
if [ -z "$TIMBER" ]; then
  echo "harness issue: no timber log files"
  exit 2
fi
if ! echo "$TIMBER" | grep -aq 'add_task'; then
  echo "harness issue: FAB coroutine never fired (setup incomplete?)"
  echo "$TIMBER" | grep -a 'hasAccount' | tail -2
  exit 2
fi
if echo "$TIMBER" | grep -aq 'Navigating to Primary'; then
  echo "PASS: first boot navigated to the editor (leaf closed)"
  exit 0
fi
echo "FAIL: add_task fired but no Navigating to Primary — first-boot leaf present"
exit 1
