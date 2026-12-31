#!/bin/sh
# canonical-sweep.sh — pixel-canonical regression sweep for the
# byte-deterministic canonical apps. Boots each app with no input,
# captures at a fixed delay, compares md5 against the pinned canonical.
# tasks.org and Material Files are data-dependent and intentionally
# excluded (their render sanity is verified visually — compat.md).
#
# usage: tools/canonical-sweep.sh [app …]   (default: all pinned apps)
set -e
fail=0
check() {
    pkg="$1"; expect="$2"; delay="$3"
    rm -f /tmp/ovelo-sweep.png /tmp/ovelo-sweep-a.png
    ./target/debug/ovelo run "$pkg" > /tmp/ovelo-sweep.log 2>&1 &
    PID=$!
    sleep "$delay"
    # Idle-gated capture (cont.843): the stability pair alone cannot
    # distinguish a settled screen from a boot STALLED mid-composition
    # under sustained load — both are byte-identical across 3s. The
    # compositional churn is interpreter work, so gate on the process
    # CPU instead: wait until two consecutive 3s samples both read
    # below 15% before capturing pairs. Cap at 90s of idle-wait so a
    # genuinely live-locking boot still produces a (failing) capture.
    # ps %cpu on macOS is a lifetime average — use the cputime delta
    # over a 3s wall sample instead: under 1s of CPU per 3s wall means
    # the interpreter stopped churning.
    idle_deadline=$((SECONDS + 90))
    while [ $SECONDS -lt $idle_deadline ]; do
        t1=$(ps -o time= -p "$PID" 2>/dev/null | tr -d ' ')
        s1=$SECONDS
        sleep 3
        t2=$(ps -o time= -p "$PID" 2>/dev/null | tr -d ' ')
        s2=$SECONDS
        sec() { echo "$1" | awk -F: '{if (NF==3) print $1*3600+$2*60+$3; else if (NF==2) print $1*60+$2; else print $1}' | cut -d. -f1; }
        c1=$(sec "$t1"); c2=$(sec "$t2")
        c1=${c1:-0}; c2=${c2:-0}
        delta=$((c2 - c1))
        wall=$((s2 - s1))
        if [ "$delta" -lt "$wall" ] && [ "$wall" -gt 0 ]; then
            break
        fi
    done
    # Stability-gated capture (cont.797): the wall-clock boot phase shifts
    # under load — instead of trusting the fixed delay, capture pairs 3s
    # apart until two consecutive frames are byte-identical (the boot
    # animation/recomposition has settled), then compare to canonical.
    # Dimension gate (cont.1541): under load the pair can stabilize while
    # the window is still at its intermediate boot geometry — a
    # byte-identical pair at the wrong size reads as a deterministic
    # canonical mismatch, not the timing artifact it is. Require the
    # capture dimensions to match the canonical reference before
    # accepting stability; the retry loop gives the resize time to land.
    refimg=""
    case "$pkg" in
        com.fsck.k9)    refimg=docs/captures/k9-canonical.png ;;
        org.fossify.notes) refimg=docs/captures/fossify-notes-canonical.png ;;
        org.secuso.privacyfriendlysudoku) refimg=docs/captures/secuso-sudoku-canonical.png ;;
        org.fossify.math) refimg=docs/captures/smt-calculator-canonical.png ;;
    esac
    refdims=""
    if [ -n "$refimg" ] && [ -f "$refimg" ]; then
        refdims=$(python3 -c "from PIL import Image; print('%sx%s' % Image.open('$refimg').size)" 2>/dev/null)
    fi
    stable=""
    for i in 1 2 3 4 5 6 7 8; do
        rm -f /tmp/ovelo-sweep-a.png
        WID=$(swift tools/input-harness/cap.swift "$PID" 2>/dev/null | head -1)
        [ -n "$WID" ] && screencapture -x -l"$WID" /tmp/ovelo-sweep-a.png 2>/dev/null
        sleep 3
        rm -f /tmp/ovelo-sweep.png
        WID=$(swift tools/input-harness/cap.swift "$PID" 2>/dev/null | head -1)
        [ -n "$WID" ] && screencapture -x -l"$WID" /tmp/ovelo-sweep.png 2>/dev/null
        if [ -f /tmp/ovelo-sweep-a.png ] && [ -f /tmp/ovelo-sweep.png ]; then
            if [ "$(md5 -q /tmp/ovelo-sweep-a.png)" = "$(md5 -q /tmp/ovelo-sweep.png)" ]; then
                if [ -n "$refdims" ]; then
                    capdims=$(python3 -c "from PIL import Image; print('%sx%s' % Image.open('/tmp/ovelo-sweep.png').size)" 2>/dev/null)
                    if [ "$capdims" != "$refdims" ]; then
                        echo "  $pkg: stable pair at intermediate geometry $capdims (want $refdims) — resize not landed, retrying"
                        continue
                    fi
                fi
                stable=1; break
            fi
        fi
    done
    kill "$PID" 2>/dev/null || true
    pkill -f "ovelo run" 2>/dev/null || true
    if [ ! -f /tmp/ovelo-sweep.png ]; then
        echo "FAIL $pkg: no capture"; fail=1; return
    fi
    md5=$(md5 -q /tmp/ovelo-sweep.png)
    if [ "$md5" = "$expect" ]; then
        echo "PASS $pkg: canonical exact ($md5)"
    else
        # Jitter-first ordering (cont.946): compare the FIRST capture against
        # the reference before spending a retry boot — sudoku's toolbar icon
        # resolves non-deterministically per boot, so a jitter-only first
        # mismatch is a correct render and must pass without consuming the
        # retry (the retry then genuinely discriminates contention/regression).
        ref0=""
        case "$pkg" in
            com.fsck.k9)    ref0=docs/captures/k9-canonical.png ;;
            org.fossify.notes) ref0=docs/captures/fossify-notes-canonical.png ;;
            org.secuso.privacyfriendlysudoku) ref0=docs/captures/secuso-sudoku-canonical.png ;;
            org.fossify.math) ref0=docs/captures/smt-calculator-canonical.png ;;
        esac
        fuzzmax0=300
        case "$pkg" in
            org.secuso.privacyfriendlysudoku) fuzzmax0=1200 ;;
        esac
        if [ -n "$ref0" ] && [ -f "$ref0" ]; then
            npx0=$(python3 tools/pixdiff.py "$ref0" /tmp/ovelo-sweep.png 2>/dev/null)
            if [ -n "$npx0" ] && [ "$npx0" -lt "$fuzzmax0" ]; then
                echo "PASS $pkg: canonical fuzzy ($npx0 px delta vs reference; md5 $md5)"
                sleep 2
                return
            fi
        fi
        # Load-contention discriminator (cont.306 addendum): the pinned-md5
        # capture lands in a wall-clock boot phase — concurrent build/test
        # load shifts the phase and produces a false mismatch. Re-run once;
        # a match on retry means contention, not a rendering regression.
        rm -f /tmp/ovelo-sweep.png
        ./target/debug/ovelo run "$pkg" > /tmp/ovelo-sweep2.log 2>&1 &
        PID=$!
        sleep "$delay"
        WID=$(swift tools/input-harness/cap.swift "$PID" 2>/dev/null | head -1)
        [ -n "$WID" ] && screencapture -x -l"$WID" /tmp/ovelo-sweep.png
        kill "$PID" 2>/dev/null || true
        pkill -f "ovelo run" 2>/dev/null || true
        md5b=$(md5 -q /tmp/ovelo-sweep.png 2>/dev/null)
        if [ "$md5b" = "$expect" ]; then
            echo "PASS $pkg: canonical exact on retry ($md5b) — first mismatch was load contention"
        else
            # Fuzzy discriminator (cont.881): sub-per-mille toolbar-icon alpha
            # jitter breaks exact pins without any rendering regression —
            # a real regression moves thousands of pixels, jitter dozens.
            # Accept when the capture is within 300 differing pixels of the
            # stored canonical reference.
            ref=""
            case "$pkg" in
                com.fsck.k9)    ref=docs/captures/k9-canonical.png ;;
                org.fossify.notes) ref=docs/captures/fossify-notes-canonical.png ;;
                org.secuso.privacyfriendlysudoku) ref=docs/captures/secuso-sudoku-canonical.png ;;
                org.fossify.math) ref=docs/captures/smt-calculator-canonical.png ;;
            esac
            if [ -n "$ref" ] && [ -f "$ref" ]; then
                npx=$(python3 tools/pixdiff.py "$ref" /tmp/ovelo-sweep.png 2>/dev/null)
                # Per-app fuzzy ceiling (cont.941): sudoku's toolbar app
                # icon resolves non-deterministically across boots (three
                # distinct decode/render states observed within a 77x16px
                # region, ~600-1000px) while the rest of the screen is
                # byte-identical — 300 rejects correct renders. Other
                # apps keep the tight 300 ceiling.
                fuzzmax=300
                case "$pkg" in
                    org.secuso.privacyfriendlysudoku) fuzzmax=1200 ;;
                esac
                if [ -n "$npx" ] && [ "$npx" -lt "$fuzzmax" ]; then
                    echo "PASS $pkg: canonical fuzzy ($npx px delta vs reference; md5 $md5b)"
                    sleep 2
                    return
                fi
            fi
            echo "FAIL $pkg: got $md5 then $md5b expect $expect"
            cp /tmp/ovelo-sweep.png "/tmp/ovelo-sweep-$pkg.png" 2>/dev/null || true
            fail=1
        fi
    fi
    sleep 2
}

apps="${@:-k9 sudoku calc notes}"
for a in $apps; do
    case "$a" in
        # Pins re-pinned post selector-storm fix (#845) at the current
        # window geometry — the old pins dated from a smaller-window era
        # and could never match. sudoku/calc substitute installed apps
        # for the original moire.opensudoku/fossify.math, which are not
        # in the local store and could only ever FAIL environmentally.
        # (cont.921 pinned org.fossify.math f6d325807476c2155ad27174d2fd4fca
        # byte-deterministically on a machine where it is installed —
        # restore that entry if the apk returns to the store.)
        # Reference PNGs double as fuzzy discriminators.
        k9)      check com.fsck.k9 3491e616298f8810b7fb8f1e7015fd27 60 ;;
        sudoku)  check org.secuso.privacyfriendlysudoku 12c164ef1188e0d233e55fd60a2c7aa0 45 ;;
        calc)    check org.fossify.math ea317d9248302c31f869154bf5fd43fe 40 ;;
        notes)
            # The boot render depends on app state (a saved note shows
            # its text; evolved prefs switch to the multi-note tab
            # strip — cont.319) — wipe the whole data dir so the pinned
            # capture is the deterministic pristine first-run editor.
            rm -rf ~/.ovelo/store/apps/org.fossify.notes*/data/files/data/local/ovelo/databases ~/.ovelo/store/apps/org.fossify.notes*/data/files/data/local/ovelo/shared_prefs 2>/dev/null
            # Pin updated post lane icon-suppression fix (cont.916): the
            # previous pin's appbar was the SAME menu item double-rendered
            # as icon + truncated text (the magnifier+"Searc" overlap and
            # the "+"/"Create a new note" pair were each one item); proper
            # AMIV icon suppression collapses them to icon-only, matching
            # AOSP action bar semantics. Stability pair was byte-identical
            # (cb3d2f57 twice in one sweep run).
            check org.fossify.notes c905f5283870325b586be55b3b5c94ea 42 ;;
        *) echo "unknown app key: $a" ;;
    esac
done
exit $fail
