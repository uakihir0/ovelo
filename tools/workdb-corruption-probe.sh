#!/bin/bash
# workdb-corruption-probe.sh — does a FRESH workdb stay clean across
# boot + unclean-kill cycles? (cont.806 follow-up a). Discriminates
# historical-abuse corruption from an ongoing runtime write-path defect.
#
# usage: tools/workdb-corruption-probe.sh
set -e
cd "$(dirname "$0")/.."
WDB="$HOME/.ovelo/store/apps/org.tasks@a038a055bf43b265/data/files/data/local/ovelo/no_backup/androidx.work.workdb"
ts=$(date +%s)
mkdir -p /tmp/workdb-probe
cp "$WDB" "/tmp/workdb-probe/workdb.backup.$ts" 2>/dev/null || true
rm -f "$WDB" "$WDB-wal" "$WDB-shm"

run_boot() {
    local killmode="$1" secs="$2"
    pkill -f "ovelo run" 2>/dev/null || true; sleep 1
    (OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run org.tasks > /tmp/workdb-probe/boot.log 2>&1 &)
    sleep "$secs"
    if [ "$killmode" = "hard" ]; then
        pkill -9 -f "ovelo run" 2>/dev/null || true
    else
        pkill -f "ovelo run" 2>/dev/null || true
    fi
    sleep 2
}

check() {
    local label="$1"
    if [ ! -f "$WDB" ]; then echo "$label: no workdb file"; return; fi
    local bad
    bad=$(sqlite3 "$WDB" "PRAGMA integrity_check;" 2>&1 | grep -vc "^ok$" || true)
    local rows
    rows=$(sqlite3 "$WDB" "SELECT count(*) FROM workspec;" 2>/dev/null || echo "?")
    echo "$label: integrity-errors=$bad rows=$rows"
    sqlite3 "$WDB" "PRAGMA integrity_check;" 2>&1 | grep -v "^ok$" | head -3
}

echo "--- cycle 1: fresh boot, clean kill"
run_boot soft 35
check "after-clean-boot"

echo "--- cycle 2: boot, SIGKILL mid-churn"
run_boot hard 35
check "after-sigkill"

echo "--- cycle 3: boot after sigkill, clean kill"
run_boot soft 35
check "after-recovery-boot"
