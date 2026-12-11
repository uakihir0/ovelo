#!/usr/bin/env python3
"""OCR detector for the tasks.org detail-navigation probe.

Passes only when detail-editor markers are visible; the task title alone is
insufficient because it is already visible in the list row before navigation.
"""
import sys
import importlib.util

spec = importlib.util.spec_from_file_location("ocrfield", "tools/ocrfield.py")
ocrfield = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ocrfield)

text = ocrfield.ocr(sys.argv[1])
tokens = [ocrfield.norm(line.split("\t", 1)[0]) for line in text.splitlines()]
joined = "\n".join(tokens)
has_priority = "priority" in joined
has_detail_row = any(x in joined for x in ("nostartdate", "noduedate", "description"))
if has_priority and has_detail_row:
    print("PASS: tasks.org detail editor markers visible")
    sys.exit(0)
print("FAIL: detail editor markers missing")
print(text)
sys.exit(1)
