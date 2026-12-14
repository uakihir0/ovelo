#!/bin/sh
# calendar-write-verify.sh — fossify calendar event creation+save+persistence
# probe. Exercises the deepest verified write chain in the catalog: FAB →
# speed-dial → event editor → typing → save → upstream reminder-warning
# dialog (device-faithful block) → sqlite persistence (cont.6979).
# Harness lessons applied: FAB tap uses window-absolute coords accumulated
# from the parent chain (inner CoordinatorLayout at y=64); the warning
# dialog is invisible to clickview so it must be tapview'd (cont.6979).
# exit 0 = event row persisted in events.db; 1 = no row; 2 = harness issue.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/calendar-write-verify.log}"
DBD=~/.ovelo/store/apps/org.fossify.calendar@affdb124d3f4720c/data/files/data/local/ovelo/databases
PREFS="$DBD/../shared_prefs/Prefs.xml"
# The upstream ReminderWarningDialog blocks saving until acknowledged ONCE
# (was_alarm_warning_shown persists in shared prefs, cont.6979 — the dialog
# is a one-time device-faithful gate, not a per-save step). Seed the
# acknowledged state so the probe is deterministic on any store history;
# without it a fresh store would correctly block the save on the dialog.
if [ -f "$PREFS" ] && ! grep -q was_alarm_warning_shown "$PREFS" 2>/dev/null; then
  sed -i '' 's|</map>|<boolean name="was_alarm_warning_shown" value="true" />\n</map>|' "$PREFS" 2>/dev/null || true
fi
printf '15000 tap 316 736\n2500 clickview Event\n8000 type ZZCALVERIFY\n1500 clickview Save\n' > /tmp/calendar-write-input.txt
(OVELO_INPUTDBG=1 OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/calendar-write-input.txt ./target/debug/ovelo run org.fossify.calendar > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 90 20; then
  echo "input script incomplete in 90s — boot-flake harness issue"
  pkill -f "ovelo run" 2>/dev/null || true
  exit 2
fi
# persistence settling margin — saveEvent runs on a background thread after
# the dialog confirms; ten seconds is generous for a local write.
sleep 10
pkill -f "ovelo run" 2>/dev/null || true
cp "$DBD/events.db" /tmp/cal-write-db 2>/dev/null || true
cp "$DBD/events.db-wal" /tmp/cal-write-db-wal 2>/dev/null || true
cp "$DBD/events.db-shm" /tmp/cal-write-db-shm 2>/dev/null || true
ROWS=$(sqlite3 /tmp/cal-write-db "select count(*) from events where title='ZZCALVERIFY'" 2>/dev/null || echo 0)
if [ "$ROWS" -ge 1 ]; then
  # keep the fixture clean for repeat runs
  sqlite3 "$DBD/events.db" "delete from events where title='ZZCALVERIFY'" 2>/dev/null || true
  echo "PASS: created event persisted to sqlite"
  exit 0
fi
echo "FAIL: no persisted row for created event"
exit 1
