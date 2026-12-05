# macOS input/capture harness for interactive app testing

Host-side CGEvent injection tools for driving guest apps end-to-end.
These are the scripts the investigation log (`docs/investigating.md`,
`/Users/devin/mf-investigation.md`) refers to as `/tmp/click.py` etc. —
kept in the repo so they survive `/tmp` cleanup.

## Tools

- `click.py X Y` — post a left mouse down/up at screen coordinates.
- `type.py TEXT` — unicode keyboard text injection.
- `key.py KEYCODE` — raw keycode injection (51 = backspace). The ctypes
  `CGEventCreateKeyboardEvent.restype = c_void_p` declaration is
  mandatory — without it the process segfaults.
- `cap.swift list` — print the frontmost ovelo window id (for
  `screencapture -l`).
- `winpos.swift` — print `pid x y w h` of ovelo windows.

## Coordinate conversion (verified)

macOS `CGWindowBounds` Y includes the ~32pt title bar, and capture
pixels scale to logical window points by the capture fraction:

```
screenX = windowX + (captureFracX * logicalWidth)
screenY = windowY + (captureFracY * logicalHeight)
```

The ovelo window is logical 360x672 unless resized. Note: the +32 title-bar
term was measured WRONG for the current frameless chrome — including it
overshoots by ~56 capture px (aiming at the settings gear hit the group
collapse chevron instead). Validated empirically against chevron/checkbox
hit positions 2026-12-05. Prefer computer-tool clicks at visual coordinates
when available; they need no conversion.

## Timing

Clicks sent before the target screen finishes composition land
unhandled even on valid buttons — verify settle by comparing captures
before clicking rather than relying on fixed sleeps, and expect
per-run bimodality in navigation dispatch (the frozen executor-dispatch
leaf class): some runs never navigate regardless of click accuracy.
