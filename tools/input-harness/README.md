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

## OVELO_INPUT_SCRIPT calibration (measured 2026-12, compat.md cont.208/211/228)

The runtime's own scripted-input path (`OVELO_INPUT_SCRIPT=<file>`,
lines `<ms> tap <x> <y>` — ms RELATIVE to script start) uses logical
window coordinates (content area 360x640, EXCLUDES the title bar).
Measured conversion from window-capture pixels (472x784 including
title bar): `input_x ≈ capture_x × 0.763`, `input_y ≈ capture_y − 35`
(approximate; prefer tall/wide targets). Verified hit targets on
Fossify Calculator: digit rows at logical y 225..635 in 82px steps,
columns at x 0..360 in 90px steps; the content bottom is y=640 —
taps outside the content area fall through to the zero-frame fallback
chain (cont.212/213) and must be avoided.

Executable examples in the repo: `tools/input-timing-guard.sh` (input
starvation regression guard) and `tools/canonical-sweep.sh` (pixel
canonical regression sweep).

### Vertical calibration correction (cont.237)

The capture-to-input conversion is not uniform: horizontal scale is exactly
472/360 = 1.311 while vertical is ~1.067 (content spans capture y 35..718).
Use `input_y = (capture_y - 35) / 1.067` for targets in the lower half of the
window — the naive subtract-35 conversion under-shoots by tens of pixels near
the bottom and can land outside the 640px content height entirely, hitting
the zero-frame fallback chain instead of the intended view.
