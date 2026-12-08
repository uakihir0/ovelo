# com.dozingcatsoftware.bouncy — pinball menu renders correctly

git: 7abe55d4ab7552ba9693be6cb818dc7a51ae92a0
date: 2026-12-08

Table carousel, Unlimited Balls checkbox, correct button widths. Menu
taps do not trigger (tapview never resolves) — unlike minesweeper/
calendar where they do. Lead: dozingcat menus may rely on onTouchEvent
rather than click listeners; if hit-testing only considers click-listener
views, custom-touch menus stay dead. Worth a dispatch audit.
