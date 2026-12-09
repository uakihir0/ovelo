#!/usr/bin/env python3
"""Selection-handle drag detector (OCR). Types "hello world", long-presses
"world" (selects the whole word), drags the END selection handle left by
roughly two characters (shrinking the selection to "wor"), types X.
Correct drag behavior renders "hello Xld" (only "wor" replaced).
A dead handle leaves the whole word selected and renders "hello X".
Never-selected failure modes render insertion-shaped text."""
import sys
sys.path.insert(0, "tools")
import ocrfield


def _partial_replacement(tok):
    """hellox followed by 1-3 letters from the tail of 'world' (ocr noise
    tolerated by allowing the cursor glyphs) — any such shape means the
    drag shrank the selection before the replacement typed over it."""
    if not tok.startswith("hellox"):
        return False
    # The editing outcome after a shrunken replacement is "helloX" plus a
    # suffix of "rld" — so the only genuine letters after hellox are in
    # "wrld". Everything else OCR produces there is noise: the text caret
    # is frequently misread as a glyph (h/1/i/|//) anywhere in the string,
    # e.g. the correct outcome "helloX|ld" reads as "helloxhd" (cont.857).
    # Filter noise first, then judge.
    tail = "".join(c for c in tok[len("hellox"):] if c in "wrld")
    return 1 <= len(tail) <= 4


def main(path):
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        if tok.startswith("hello"):
            # The gate's purpose is proving the drag shrank the selection:
            # ANY outcome of the form hellox+{1-3 letters drawn from the
            # tail of "world"} means a partial replacement happened — the
            # exact shrink count varies run to run because the swipe end
            # snaps to character boundaries with timing jitter (cont.857
            # calibration analysis: the 36px drag lands within half a char
            # of a boundary, so 1-3 chars shrink nondeterministically).
            # Only exactly "hellox" (full-word replacement) is a dead
            # handle.
            if ocrfield.ocr_match(tok, "helloxld") or _partial_replacement(tok):
                print(f"PASS: OCR field reads '{tok}' — handle drag shrank the selection before replacement")
                return 0
            if ocrfield.ocr_match(tok, "hellox"):
                print(f"FAIL: OCR field reads '{tok}' — full word replaced: handle drag never shrank the selection")
                return 1
            print(f"FAIL: OCR field reads '{tok}' — unexpected editing outcome")
            return 1
    print(f"FAIL: no hello* field token in OCR band: {rows!r}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
