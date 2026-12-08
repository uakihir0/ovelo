# minesweeper full game interaction at 26b9f976

COMPLETE FLOW: Skip tutorial -> menu -> New Game -> game board with
mine counter (Easy/7), full grid, Mark mines toggle. Input chain
verified end-to-end.

KEY CALIBRATION UNLOCK: window captures include the ~32px macOS title
bar — logical input y = capture_y - 32. The hit-test dump
(OVELO_TOUCHDBG) shows exact logical button rects (root 0,0,360,640).
