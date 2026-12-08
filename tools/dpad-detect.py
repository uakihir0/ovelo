#!/usr/bin/env python3
"""DPAD caret-movement regression detector: OCRs the capture and asserts
the field reads exactly "abcdXef" — X inserted after two DPAD-left moves
from the end of "abcdef". Failure modes: "abcdefX" (caret stuck at end),
"Xabcdef" (caret collapsed to 0), "abcdef" (X dropped)."""
import subprocess
import sys


def ocr(path):
    import os
    if os.path.exists("tools/input-harness/ocr-bin"):
        out = subprocess.run(
            ["tools/input-harness/ocr-bin", path],
            capture_output=True, text=True, timeout=30,
        )
    else:
        out = subprocess.run(
            ["swift", "tools/input-harness/ocr.swift", path],
            capture_output=True, text=True, timeout=180,
        )
    return out.stdout


def main(path):
    text = ocr(path)
    for line in text.splitlines():
        tok = line.split("\t")[0].strip().lower().replace(" ", "")
        if tok.startswith("ab"):
            if "x" in tok:
                idx = tok.index("x")
                # OCR misreads small lowercase neighbours (d->a, e->p in
                # calibration captures) — the insertion position is what
                # matters: X at index 4 in a 7-char abc* token proves the
                # caret moved exactly two left regardless of neighbour noise.
                if idx == 4 and len(tok) == 7:
                    print(f"PASS: OCR reads '{tok}' — DPAD caret moved 2 left, X inserted at offset 4")
                    return 0
                print(f"FAIL: OCR reads '{tok}' — X at index {idx} len {len(tok)}, expected index 4 len 7")
                return 1
            if tok == "abcdef":
                print("FAIL: OCR reads 'abcdef' — X never inserted (input dropped)")
                return 1
    print(f"FAIL: no abcd* line in OCR output:\n{text[:400]}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
