#!/bin/bash
# Deterministic K-9 backspace verification (failing-first regression harness).
# Types test@example.com then sends 5x KEYCODE_DEL; the visible text must
# shrink to test@exampl. Detector: bright columns in the field — full text
# ends at x247, five deletions move the end to ~x201. PASSES since
# cont.360 (DEL routes through the input connection as
# deleteSurroundingText) + cont.450 (script recalibrated to the y480/x178
# coordinates of cont.311 — the script's stale pre-calibration taps were
# the only remaining failure source).
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
[ -x tools/input-harness/ocr-bin ] || swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
OUT="${1:-/tmp/ovelo-backspace-verify.png}"
LOG="${2:-/tmp/ovelo-backspace-verify.log}"
(OVELO_INPUT_SCRIPT=tools/k9-backspace-script.txt OVELO_KEYDBG=1 ./target/debug/ovelo run com.fsck.k9 > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 400 85; then echo "input script incomplete in 400s — boot-flake harness issue"; fi
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
if [ -z "$WID" ]; then echo "FAIL: no ovelo window found"; pkill -f "ovelo run" 2>/dev/null || true; exit 2; fi
screencapture -x -l"$WID" "$OUT"
pkill -f "ovelo run" 2>/dev/null || true
inputs=$(grep -c "keydbg] input" "$LOG" 2>/dev/null || true)
echo "input events: $inputs"
# OCR metric (cont.804): theme resolution moved K-9 to its correct light
# rendering, making the bright/dark-pixel metrics theme-dependent noise.
# OCR reads the field text directly: correct deletion renders
# "test@exampl" (16 chars minus 5); the undeleted full string ends
# ".com".
verdict=$(python3 - "$OUT" 2>/dev/null <<'PYEOF'
import sys
sys.path.insert(0, "tools")
import ocrfield
rows = ocrfield.field_lines(ocrfield.ocr(sys.argv[1]))
for tok in rows:
    if tok.startswith("test@exa"):
        if ".com" in tok or "example.com" in tok or len(tok) >= 15:
            print("nodelete:" + tok)
        elif ocrfield.ocr_match(tok, "test@exampl"):
            print("pass:" + tok)
        else:
            print("partial:" + tok)
        break
else:
    print("notext:" + repr(rows))
PYEOF
)
echo "ocr verdict: $verdict"
case "$verdict" in
  pass:*)
    echo "PASS: backspace deletion visible — OCR reads '${verdict#pass:}' (correct 11-char render)"
    exit 0
    ;;
  notext:*)
    echo "FAIL: typing itself did not land (harness/navigation issue) — ${verdict#notext:}"
    exit 2
    ;;
  *)
    echo "FAIL: deletion imprecise or missing — OCR reads '${verdict#*:}' (edit-op path bug)"
    exit 1
    ;;
esac
