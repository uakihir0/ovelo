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
