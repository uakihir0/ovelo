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


# Glyphs the text caret is misread as. The rendered caret is a thin
# vertical bar, often with serifs — Vision reads it as l/1/i/|/t/+/!
# depending on the font (! observed post text-rendering rework, the
# serifed bar reading as a bang — the field itself was pixel-correct).
# Interior occurrences matter: after a mid-text
# edit the caret sits inside the string, not at its end (cont.841 —
# "hello X<caret>ld" OCR'd as "helloxtd").
CURSOR_NOISE = "l1i|t+!"


def _drop_one_noise(tok):
    """The token with exactly one cursor-noise char removed, every
    single-position variant (deduped, order-stable)."""
    out = []
    for i, c in enumerate(tok):
        if c in CURSOR_NOISE:
            v = tok[:i] + tok[i + 1:]
            if v not in out:
                out.append(v)
    return out


def ocr_match(tok, exp):
    """Cursor-tolerant equality: the caret is frequently misread as a
    noise glyph — trailing at the end of the field, or interior when the
    edit left the caret mid-text. Accept the exact string, the string
    plus up to two trailing noise chars, or the string with one noise
    char inserted anywhere."""
    if tok == exp:
        return True
    if tok.startswith(exp) and 0 < len(tok) - len(exp) <= 2:
        return all(c in CURSOR_NOISE for c in tok[len(exp):])
    if len(tok) - len(exp) == 1:
        return exp in _drop_one_noise(tok)
    if len(tok) == len(exp):
        # Substitution form: the caret glyph merges with its neighbor —
        # one position differs and the misread char is cursor noise
        # (cont.841: "hello X<caret>ld" read as "helloxtd", the caret+l
        # fusing into a single t-shaped glyph).
        diff = [i for i in range(len(exp)) if tok[i] != exp[i]]
        return len(diff) == 1 and tok[diff[0]] in CURSOR_NOISE
    return False
