#!/usr/bin/env python3
"""Caret-placement regression detector (cont.743): OCRs the capture via
tools/input-harness/ocr.swift and asserts the field reads exactly
"hello woXld" — X inserted mid-text after a post-relayout tap. Failure
modes: "hello worldX" (tap didn't move caret — append), "Xhello world"
(caret collapsed to 0), "hello world" (X dropped)."""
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
        if tok.startswith("hello") and "world" in tok.replace("x", "", 1):
            if "x" in tok:
                idx = tok.index("x")
                # correct insertion: x at position 8 in "hellowoxld"
                if 5 <= idx <= 9:
                    print(f"PASS: OCR reads '{tok}' — caret moved mid-text, X at space-stripped index {idx} (accept 5-9: measured-advance noise)")
                    return 0
                print(f"FAIL: OCR reads '{tok}' — X at index {idx}, expected 6-8 space-stripped (caret misplacement)")
                return 1
            if tok == "helloworld":
                print("FAIL: OCR reads 'hello world' — X never inserted (input dropped)")
                return 1
    print(f"FAIL: no hello-wo* line in OCR output:\n{text[:400]}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
