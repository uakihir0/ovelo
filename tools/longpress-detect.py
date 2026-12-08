#!/usr/bin/env python3
"""Long-press word-selection detector (OCR, cont.804). Types hello world, long-presses in world, types X — correct render hello X."""
import sys
sys.path.insert(0, "tools")
import ocrfield


def main(path):
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        if tok.startswith("hello"):
            if ocrfield.ocr_match(tok, "hellox"):
                print(f"PASS: OCR field reads '{tok}' — long-press word selection replaced 'world' with X")
                return 0
            print(f"FAIL: OCR field reads '{tok}' — word selection dead or miscommitted")
            return 1
    print(f"FAIL: no hello* field token in OCR band: {rows!r}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
