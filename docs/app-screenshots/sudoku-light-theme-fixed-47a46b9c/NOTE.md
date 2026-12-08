# zakharenka sudoku — light theme fixed, near pixel-perfect

git: 47a46b9ce430319a8235d6e2c7649f9f401d3f81
date: 2026-12-08

FIX: freshly-constructed Configuration objects fell back to uiMode
0x21 (NIGHT_YES) regardless of host appearance — apps reading uiMode
directly (not isNightModeActive) always saw night. Fallback now honors
day_mode(). Result: paper-cream sketch-style light theme matching the
F-Droid ground truth almost exactly — compare comparison-opensudoku.
