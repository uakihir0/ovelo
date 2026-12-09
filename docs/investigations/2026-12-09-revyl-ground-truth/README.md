# Revyl ground-truth comparison — K-9 onboarding (2026-12-09)

Real-device truth captured on a Revyl cloud **Pixel 7, Android 14, 1080x2400**
running the byte-identical pinned K-9 apk (sha256
`f2b7f38371f331636a5100bbc89b1c0bf8996548246c3a7966f13b188c897876`, served as
`https://f-droid.org/repo/com.fsck.k9_39047.apk` — verified hash-equal to the
pinned bytes). Capture procedure: `revyl device start --platform android`,
`device install --app-url <fdroid-url>`, launch, tap-through with screenshots.
Device time cost ~10 min; session stopped immediately after capture.

## Truth captures (this directory)

| file | screen |
|---|---|
| welcome.png | onboarding welcome (logo disc, K-9 Mail, Get started) |
| add-account.png | Add Account intermediates (Add an email account / Sign in with Thundermail) |
| email-empty.png | email input screen, unfocused |
| email-focused.png | email field focused, floating label in notch, empty |
| cursor-handle.png | cursor placed in text — single teardrop handle + Select-all/Autofill toolbar |
| select-all.png | select-all state — highlight, TWO circular handles, Cut/Copy toolbar |
| ovelo-welcome.png | ovelo's welcome render (same build as canonical pin 3491e616) |
| ovelo-email-after-edit.png | ovelo's email screen after the longpress edit |

## Measured truth facts (device pixels, 1080x2400)

- Email field outline bounds: `[84,1173][996,1341]` — 912x168 px, side margins 84px
- "hello world" text (11 chars): spans x≈122..344 inside the field — ~20px/char advance
- Cursor handle: teardrop below the text line, tip at the cursor x, body ~35px wide
- Selection handles (select-all): two filled circles hanging below the text
  baseline; the START circle center protrudes LEFT of the selection start by
  ~30px, the END circle protrudes RIGHT of the selection end; vertically
  centered on the field's bottom outline edge
- Selection highlight: translucent maroon fill exactly covering the glyph run
- Floating toolbar: pill-shaped, anchored above the selection start,
  overlapping the field outline

## Divergences (ovelo vs truth), severity-ordered

1. **MISSING composable content on the email screen** — "Sign in with
   Thundermail" and "Scan QR code" buttons and the "or" divider do not render
   AT ALL in ovelo (compare email-empty.png vs ovelo-email-after-edit.png).
   Both buttons carry vector-drawable icons; the icon-free Back/Next buttons
   do render. Prime suspect: vector-icon measurement/draw killing the button
   composition, or a layout pass gap in the upper container. NOTE: parallel
   lane is actively working vector/raster fidelity (cont.844-848) — cross-check
   before duplicating.
2. **OutlinedTextField outline never draws** — no border rectangle at all in
   ovelo. In truth the field is a rounded-outline box 912x168 with the label
   notched into the top border.
3. **Floating label rendering** — ovelo draws the label with a line THROUGH it
   (reads as strikethrough) instead of the outline-notch placement.
4. **Welcome logo backdrop shape** — truth renders a circular light-gray disc
   behind the logo (welcome.png); ovelo renders a square region
   (ovelo-welcome.png). Circle clipping/shape masking missing.
5. **Logo proportion distortion** — ovelo's logo renders squished/clipped in
   the header position (ovelo-email-after-edit.png) vs correct proportions in
   truth.
6. **Button shape** — truth Back/Next are full pills; ovelo's Back is a
   square-cornered rectangle.
7. **Vertical spacing distribution** — the middle gap distribution differs
   substantially (ovelo leaves a much larger empty middle region).

## Selection-handle leaf cross-reference (cont.816/817/823)

Truth settles the positioning model questions:
- selection handles ARE circular blobs hanging below the text at the
  selection edges — matching the wrap-sized 25x25 popup windows ovelo's probe
  measured (xy-translate to (61,424)/(124,424)), NOT full-screen windows.
  The teardrop shape is the cursor handle only.
- The selection highlight must paint inside the field behind the glyphs —
  ovelo currently renders no highlight (in-field draw path leaf, cont.816).
- The toolbar pill anchors above the selection START, overlapping the field.

## Convergence note (same evening)

After the parallel lane's dpi/resource-resolution fixes, ovelo's Add
Account screen now renders "Sign in with Thundermail" (with icon), the
"– or –" divider and "What is Thundermail?" — divergence (1) is closing
on the intermediate screen. The email screen still misses the
Thundermail/Scan-QR buttons and the field outline as of the latest
capture.


## Status update 2026-12-09 (post parallel-lane fidelity work)

Re-captured on build 70e4a35e (fast-path lane + parallel rendering fixes):

- FIXED: logo proportions now correct; K-9 Mail title correct; Next button
  pill-shaped with correct fill; selection handles both render at correct
  selection edges (cont.851); field text input/echo fully working.
- STILL DIVERGENT:
  1. "Sign in with Thundermail" + "Scan QR code" buttons entirely absent —
     including their TEXT, so this is a composition/measure failure of the
     whole subtree, not a stroke-fidelity issue. The "or" divider row is
     likewise absent. These composables sit between the logo header and the
     email field in the truth layout.
  2. OutlinedTextField outline — no rounded-rect border; only a horizontal
     line renders THROUGH the floating label position (the label-notch
     inversion: the outline top edge draws across the label instead of
     breaking for it).
  3. Back button renders square-cornered thin-outline instead of a pill.
  4. RippleHostView frame anomaly in treedump: container at x=360
     (off-screen right) with host child at (0,0,184,40).
- treedump note: compose layout nodes do not appear in the dex-view
  treedump (only the view-system skeleton: FitWindows > ContentFrame >
  ComposeView > AndroidComposeView) — discriminating composition-vs-measure
  for the missing buttons needs either a compose layout-node dump or
  hit-test evidence.

## 2026-12-10 update — pill strokes fixed, clipOutRect inversion fixed (cont.856)

Fixed and verified visually:
- All outline buttons (Thundermail / Scan QR / Back) now render as correct
  pill strokes via Canvas::stroke_round_rect.
- clipOutRect was recorded as an intersecting ClipRect — exact semantic
  inversion — now a no-op approximation like clipOutPath.

Current precise leaf state on the email screen (probe /tmp/k9-rf4.log,
capture /tmp/k9-pill2.png):
1. **Field outline invisible despite correct emission**: op stream emits
   RoundRect (0.5,0.5,295.5,55.5) rx 3.5 style=STROKE argb opaque
   (#446) with NO clip in scope. stroke_round_rect geometry verified
   correct by offline replication. Pixel scan of the capture finds zero
   outline-colored pixels anywhere on screen. Next step: print device
   coords for shape ops in REPLAYFULL (blocked: gate suite running,
   crates frozen) to determine whether the translate chain places it
   offscreen (RippleHostView x=360 anomaly is a suspect).
2. **Label spurious underline**: a dark-mauve line exactly the label
   width (86px capture) renders beneath "Email address" — same color as
   the label text (95,48,61), so it is part of the label/decorated-text
   rendering, NOT the field outline. Also the label sits at the input
   position instead of floating to the outline top edge — the float
   animation/state may be stuck, which would also explain why the
   notch clip band kept animating widths in the op stream.


## 2026-12-10 resolution — field outline FIXED (cont.857)

Both remaining leaves from the morning are resolved or precisely explained:

1. **Field outline invisible** — ROOT CAUSE FOUND AND FIXED: the compose
   material3 notch cutout uses the legacy 6-arg `clipRect(l,t,r,b,
   Region.Op)` with `Region.Op.DIFFERENCE`; the runtime ignored the op
   parameter and recorded a positive intersect clip, exactly inverting
   the semantics. The border ring survived only inside the label band —
   the "strikethrough" line was the clipped fragment of the border top
   edge, not a text decoration. Fixed together with the sibling cases
   (`clipOutRect`, inverse fill-type `clipPath`); the outline now
   renders as a complete rounded ring matching truth.
2. **Label "underline"** — was never a text decoration: it was the
   clipped border fragment (same color family as the label). Gone as a
   mystery; the thin line now visible behind the label is the expected
   no-op-difference approximation artifact (border draws through the
   notch). True difference clipping would cut the notch cleanly —
   deferred as disproportionate.

Residual divergences on the email screen, in priority order:
- Label notch artifact (thin line through label text) — deferred above
- Label float position: in the unfocused truth the label sits centered
  inside the field; ovelo draws it at the top edge even unfocused —
  hmm, actually matches the focused truth — focus-state handling needs
  a dedicated look (the truth empty capture is unfocused, ovelo boots
  into a focused field).
- Intermittent boot-time animation/render stalls (flakiness source).
