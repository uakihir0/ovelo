# org.secuso.privacyfriendlyminesweeper — menu→game navigation interactive

git: bb78d90ef0216f3dd452264037f1e17886ae1d3d
date: 2026-12-08

tapview "New Game" resolves AppCompatButton frame (36,16,324,66),
claimed a1, and navigates into the real game: minefield grid renders
correctly in theme blue, difficulty label + mine count (7) live, "Mark
mines" mode button present. In-board cell taps arrive end-to-end but
reveal no tiles — hit-frame offset consistent with the measure-collapse
leaf family.
