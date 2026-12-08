#!/usr/bin/env python3
"""Shift-selection replacement detector (OCR, cont.804). Types aaaaaaaa, shift+DPAD-left x3, types X — correct render aaaaaX."""
import sys
sys.path.insert(0, "tools")
import ocrfield


def main(path):
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        if tok.startswith("aaaa"):
            if ocrfield.ocr_match(tok, "aaaaax"):
                print(f"PASS: OCR field reads '{tok}' — shift-selection replaced exactly 3 chars")
                return 0
            print(f"FAIL: OCR field reads '{tok}' — selection dead or misextended")
            return 1
    print(f"FAIL: no aaaa* field token in OCR band: {rows!r}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
