# macOS input/capture harness for interactive app testing

Host-side CGEvent injection tools for driving guest apps end-to-end. These are
the scripts investigation notes refer to as `/tmp/click.py`, `/tmp/type.py`,
and similar; they live in the repo so they survive `/tmp` cleanup.

## Tools

- `click.py X Y` — post a left mouse down/up at screen coordinates.
- `type.py TEXT` — Unicode keyboard text injection.
- `key.py KEYCODE` — raw keycode injection (51 = backspace). The ctypes
  `CGEventCreateKeyboardEvent.restype = c_void_p` declaration is mandatory;
  without it the process can segfault.
- `cap.swift list` — print the frontmost ovelo window id for `screencapture -l`.
  NEVER invoke it in a polling loop as `swift cap.swift` — the interpreter
  compiles on cache-miss and concurrent/rapid invocations jam on the build
  lock, silently returning empty window ids while the window is onscreen
  (cont.7028 — this artifact fabricated an entire phantom boot-latency
  investigation). For series/loops compile once and loop the binary:
  `swiftc tools/input-harness/cap.swift -o /tmp/capbin` (0.2s per call).
- `winpos.swift` — print `window-id x y w h` of ovelo windows.

## Coordinate conversion

macOS `CGWindowBounds` Y includes window chrome, while guest input coordinates
are logical surface pixels in the content area. The current ovelo window is
logical 360x780 content (verify with `OVELO_TOUCHDBG=1` — the root frames print
as `0,0,360,780`); older notes describing 360x640 are stale geometry.

For `OVELO_INPUT_SCRIPT` use logical content coordinates directly. Do NOT trust
any fixed capture-to-logical conversion table — scales have changed with every
window-geometry revision and a wrong conversion silently lands taps in empty
space, which is indistinguishable from broken input handling downstream
(compose consumes full-window touches whether or not a button is hit). The
reliable method: measure the target and the content region bounds in capture
pixels directly (the content is the dark region below the titlebar), then
convert by proportion — `logical_x = (px - content_left) / content_width * 360`,
`logical_y = (py - content_top) / content_height * 780`.

Prefer `tapview` or `clickview` for semantic targets when possible; fixed
coordinates are brittle under layout collapse and composition variance.
`tapview` resolves compose content too: any label visible on screen passed
through the raster canvas and is indexed per frame, so a substring of the
target's rendered text centers the tap on it — multi-screen flows can be
driven purely by visible labels (verified three screens deep in K-9).

## Timing and settling

Clicks sent before the target screen finishes composition can land unhandled
even on valid buttons. Verify settle by comparing captures or landmarks rather
than relying on fixed sleeps. Boot-to-boot composition variance is real: retry
before treating a negative click result as a regression.

## `OVELO_INPUT_SCRIPT`

The runtime's deterministic scripted-input path uses lines whose first field is
a millisecond delay added to the running script clock (not absolute time since
script start). Commands expand into primitive events and may advance that clock
by command-specific padding: `type` costs about 160ms per character, `swipe`
300ms, `key`/`tapview` 120ms, `hold` 1460ms, and similar. Ordinary `tap` is an
important exception: its up event is scheduled 90ms later but it does not
advance the script clock, so the next delay is effectively measured from tap
down. Consult the parser when exact inter-command timing matters.

```
1000 tap 180 300
500 type hello world
200 key back
500 tapview Sign in
500 clickview Save
```

Supported forms in the current CLI include `tap`, `tapgap`, `hold`, `holdms`,
`type`, `key`, `skey`, `pause`, `resume`, `waitidle`, `swipe`, `tapview`, and
`clickview`. `waitidle <quiet-ms>` waits for frame-generation stability and is
the preferred settle primitive. `tapview` resolves visible text at fire time
and taps the actual center; `clickview` bypasses hit-testing and invokes
`performClick` directly. See the parser in `crates/ovelo-cli/src/main.rs` for
exact current syntax before adding scripts.

Executable regression examples live one directory up in `tools/`, especially
`run-all-gates.sh`, `canonical-sweep.sh`, `typing-verify.sh`,
`notes-typing-verify.sh`, and `voicerecorder-verify.sh`.

## Animation time dilation and `OVELO_TIMEWARP`

Under interpretation every rendered frame costs wall-clock seconds, so
fling/scroll animations — which advance per frame — stretch over tens of
seconds even though `doFrame` receives real monotonic timestamps. Two
harness consequences (cont.7850): after a scripted swipe sequence, insert
a LONG `waitidle` (100-240s) before any `tapview` of a target that the
scroll is supposed to reveal, and trust the tapview visibility guard —
an out-of-surface resolution is treated as a miss and re-arms until the
target actually scrolls into view. `OVELO_TIMEWARP=N` fast-forwards the
monotonic clock by N (compose animation progress is computed from
frame-time deltas, so transitions complete in 1/N wall time) while
leaving `currentTimeMillis` real — use it for verification runs whose
flows cross scroll or transition animations.

## Scroll-gesture gotchas

A swipe whose DOWN event lands inside a text field is consumed for text
selection, not scrolling — the drag never reaches the scrollable
container. In dense forms (feeder's edit-feed screen is the canonical
case: big multiline fields fill mid-screen) start swipes on passive
content or a margin, never at x centered on a field. Symptom of this
trap: pre/post-swipe captures are pixel-identical (verified on the
edit-feed column, cont.7858 era). Separately: modern compose screens
often compress or shift their scrolling content so action buttons are
already visible at composition — ALWAYS check with a shadowless capture
(`screencapture -o`) whether the target is already visible before
scripting any scroll at all. `screencapture -l` WITHOUT `-o` includes
the window shadow: capture dimensions then exceed the logical window
non-uniformly and every coordinate measured from such a capture is
wrong by tens of px.
