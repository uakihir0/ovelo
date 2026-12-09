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


def main(path):
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        if tok.startswith("hello"):
            if ocrfield.ocr_match(tok, "helloxld"):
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
