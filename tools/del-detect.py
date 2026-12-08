#!/usr/bin/env python3
"""Delete-precision detector (OCR, cont.804). Types aaaaaaaa then 4x DEL — correct render aaaa. Replaces the bright-pixel metric that went vacuous in the light theme."""
import sys
sys.path.insert(0, "tools")
import ocrfield


def main(path):
    rows = ocrfield.field_lines(ocrfield.ocr(path))
    for tok in rows:
        core = tok.rstrip("l1i|")
        if core and set(core) == {"a"}:
            if len(core) == 4:
                print(f"PASS: OCR field reads '{tok}' — exactly the surviving quartet")
                return 0
            print(f"FAIL: OCR field reads '{tok}' ({len(core)} chars) — delete imprecise/missing")
            return 1
    print(f"FAIL: no all-a field token in OCR band: {rows!r}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
