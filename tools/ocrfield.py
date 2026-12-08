"""Shared OCR helpers for the editing gates (cont.804).

The K-9 editing gates historically measured bright-pixel columns, which
only worked while the app rendered a dark theme with light text. Theme
resolution fixes moved apps to their correct light rendering, making
every bright-pixel metric vacuous (the light background alone exceeds
the brightness threshold). OCR is theme-independent: these helpers run
the Vision-based OCR harness and extract the text-input field line.
"""
import os
import subprocess

BIN = "tools/input-harness/ocr-bin"


def ocr(path):
    if os.path.exists(BIN):
        cmd = [BIN, path]
        timeout = 30
    else:
        cmd = ["swift", "tools/input-harness/ocr.swift", path]
        timeout = 180
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return out.stdout


# Vision occasionally recognizes Latin glyphs as Cyrillic/Greek homoglyphs
# (cont.804 — "aaaa" in the K-9 field read back as Cyrillic U+0430 x4).
# Fold the common confusables to Latin before matching.
HOMOGLYPHS = str.maketrans({
    "\u0430": "a", "\u0435": "e", "\u043e": "o", "\u0440": "p",
    "\u0441": "c", "\u0445": "x", "\u0443": "y", "\u0456": "i",
    "\u0458": "j", "\u04bb": "h", "\u0455": "s", "\u0442": "t",
    "\u043c": "m", "\u043d": "h", "\u043a": "k", "\u0432": "b",
    "\u03b1": "a", "\u03bf": "o", "\u03b5": "e", "\u03c1": "p",
    "\u03c7": "x", "\u03b9": "i", "\u03ba": "k", "\u03bd": "v",
    "\u03c4": "t", "\u03c5": "u",
})


def norm(tok):
    return tok.strip().lower().replace(" ", "").translate(HOMOGLYPHS)


def field_lines(text, y_lo=380, y_hi=540):
    """OCR observations whose vertical position sits in the text-input
    band (compact layout y403-426, full layout y494-520). Returns the
    normalized tokens, longest first (the field text is the longest
    ascii run in the band — labels are shorter)."""
    rows = []
    for line in text.splitlines():
        parts = line.split("\t")
        if len(parts) < 5:
            continue
        try:
            y0 = int(parts[2])
        except ValueError:
            continue
        if y_lo <= y0 <= y_hi:
            rows.append(norm(parts[0]))
    rows.sort(key=len, reverse=True)
    return rows


def ocr_match(tok, exp):
    """Cursor-tolerant equality: the caret at the end of the field text is
    frequently misread as a trailing l/1/i/| — accept the exact string or
    the string plus up to two such trailing noise chars."""
    if tok == exp:
        return True
    if tok.startswith(exp) and 0 < len(tok) - len(exp) <= 2:
        return all(c in "l1i|" for c in tok[len(exp):])
    return False
