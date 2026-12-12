#!/bin/sh
# tasks-create-verify.sh — tasks.org task creation+save+persistence probe.
# Requires the seeded tasks.org store fixture. Fixed-cadence input after the
# FAB tap: the focused title field's caret blink keeps the frame generation
# advancing forever, so waitidle would hold to its cap and starve the save
# tap (cont.958 probe-hygiene note).
# exit 0 = typed task row persisted in the sqlite store; 1 = no row;
# exit 2 = harness/boot issue.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/tasks-create-verify.log}"
DBD=~/.ovelo/store/apps/org.tasks@a038a055bf43b265/data/files/data/local/ovelo/databases
printf "12000 tap 164 689\n5000 type ZZVERIFY\n1500 tap 24 42\n" > /tmp/tasks-create-input.txt
(OVELO_INPUTDBG=1 OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/tasks-create-input.txt ./target/debug/ovelo run org.tasks > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 90 20; then
  echo "input script incomplete in 90s — boot-flake harness issue"
  pkill -f "ovelo run" 2>/dev/null || true
  exit 2
fi
# persistence settling margin — the save coroutine + insert complete after
# the last scripted event; ten seconds is generous for a local write.
sleep 10
pkill -f "ovelo run" 2>/dev/null || true
cp "$DBD/database" /tmp/tasks-create-db 2>/dev/null || true
cp "$DBD/database-wal" /tmp/tasks-create-db-wal 2>/dev/null || true
ROWS=$(sqlite3 /tmp/tasks-create-db "select count(*) from tasks where title='ZZVERIFY'" 2>/dev/null || echo 0)
if [ "$ROWS" -ge 1 ]; then
  # keep the fixture clean for repeat runs
  sqlite3 "$DBD/database" "delete from tasks where title='ZZVERIFY'" 2>/dev/null || true
  echo "PASS: created task persisted to sqlite"
  exit 0
fi
echo "FAIL: no persisted row for created task"
exit 1
