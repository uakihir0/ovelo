# countinsert.py — batch compat-row inserter

Reads JSON lines on stdin: `{"pkg","name","evidence","caveats","shot"}`.
Copies the shot into docs/app-screenshots/, appends rows with dense
numbering after the current max, dedupes by normalized name, pkg= string,
and sha1(pkg)[:9] screenshot-hash suffix.

Usage: `python3 tools/countinsert.py < wave.jsonl`

Caveats: hash-dedup misses rows inserted before the sha1(pkg) scheme —
dup-name is the reliable net. Same-name distinct apps need manual
disambiguation in the display name (e.g. author suffix).
