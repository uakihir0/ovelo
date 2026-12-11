
- `com.chess.clock/launch.png`, `nl.hansdezwart.bgclock/launch.png`, `com.marceljurtz.lifecounter/launch.png` (61ecd253): chess clocks + MTG life counter render richly.
- `kaba.yucata.envoy/launch.png` (61ecd253): yucata board-game client renders.
- `gmdice-fullrow.png` (61ecd253): gmdice bottom dice-button row now renders FULLY — earlier bottom-truncation (cont.813) no longer reproduces in gmdice after upstream measure fixes; the capture black band is window-shadow artifact, not clipped content. Entry needs revisit.
- `org.codeberg.scovillo.bubble/nickname.png` (61ecd253): bubble nickname screen; tapview resolves "Play offline" but app requires typing a name first — type into EditText did not land (focus/type path).

- `org.secuso.privacyfriendlyboardgameclock/main-780.png`, `newgame-form.png` (30e0eef2): at the new 780px window height the main menu buttons render fully (no truncation), New Game tap navigates to a complete game-setup form — Game Name/Mode spinner, Chess Clock checkbox, h/m/s time pickers (game 1h0m0s, round 0h5m0s), Reset/Increase checkboxes, CONFIRM button (correctly greyed-disabled while validation unmet). Deep interactive navigation verified end-to-end.
- `regex-640-clipped.png` vs `regex-780.png` (30e0eef2): bottom key row clipped identically at both window heights — proof the regex overflow is measure-semantics, not host window geometry (cont.814 resolved).

- `org.secuso.privacyfriendlyboardgameclock/compare.png` (e3a07711): ground-truth comparison — the setup FORM layout matches the Android truth closely (same rows/pickers/checkbox structure), but the main menu center shows a BLACK SQUARE where the app logo image should render — image/vector-drawable loading leaf affecting the welcome screen.

- census-batch45.txt + per-app launch.png (189d0845): batch45 census — 39/78 rich renders. Notable: chibe onboarding (vector clock illustration pixel-rich), quickdic, pointim login, ccgt, miroir.

- census-batch67.txt, census-latest.txt (8a27f234): parallel-safe census by window-title matching — 121 apps swept in ~10min (3 lanes). 62 rich renders including openwith onboarding, tuty.fruty.slot (27353 colors), blokish 2208. Consolidated census: 119/235 rich.
- canary regression check at 780px window (8a27f234): ALL 26 re-swept canaries within noise of baseline; gmdice improved 760→1140. Window height change verified non-regressing.
- compare-opencalculator.png, compare-quicktiles.png, compare-miroir.png: ground-truth comparisons exposing (1) material3 shape/tonal-color leaf — flat gray rects vs rounded tinted buttons, (2) windowBackground/colorSurface misresolution — purple instead of dark surface, (3) miroir preset button labels missing.
- io.github.hathibelagal.mykanji (census batch8q): NEAR-PIXEL-PERFECT quiz app — pastel pink UI, cat mascot, kanji with ruby text (CJK rendering works), rounded answer buttons with flower icons. INTERACTIVE: tapview on "Round, circular" advanced the quiz to the next kanji (川 with new options) — full quiz loop functional.
- de.hampager.dapnetmobile: DAPNET logo image + full privacy policy text renders — bitmap drawable + scrollable text chain works.
- timur.webrtc.check: dark blue gradient + watermark + styled typography renders cleanly.
- de.huepping.wortmuehle: word-game grid renders richly (wood-texture letter tiles, counters, buttons). INTERACTIVE: coordinate tap on "Mischen" shuffled the letter grid — game buttons functional.
- org.primftpd radio fix: RadioButton affordance now ring+dot (AOSP) instead of square checkbox — see radio-fixed.png vs compare.png. Full settings structure renders: IP/protocol/user/storage sections all correct.
- com.dozingcatsoftware.vectorcamera compare: control chrome pixel-close to truth (gear/shutter/HQ/flash/palette icons all correct); preview empty because no camera bridged — hardware leaf, not rendering.
- org.itxtech.daedalus — uncaught 0, app bar + drawer renders — 0371d5e5e
