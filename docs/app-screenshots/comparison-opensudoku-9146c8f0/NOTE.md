# comparison: opensudoku in-game vs F-Droid ground truth

git: 9146c8f0538840deeabc5e0849e7734828fc95a0
date: 2026-12-08

STRUCTURE matches: grid, pencil marks, cell highlight, numpad, hint row,
mistakes/timer all present and correct. DELTA: theme renders dark in
ovelo while ground truth is light blue. uiMode minting and night/notnight
bucket resolution both honor day_mode() (host is light) — inconclusive
whether app-default dark or a night-detection gap; needs same-state
emulator comparison to resolve. zakharenka sudoku pair shows the same
pattern (structure exact, theme dark).
