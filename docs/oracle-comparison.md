# Oracle comparison: ovelo vs apksim ground truth

How to verify ovelo's rendering fidelity against a ground-truth reference
instead of judging screenshots by eye. Established when the fidelity bar
became "pixel-perfect is the claim, prove it" — see journal cont.10085/10086.

## The oracle

[apksim](https://github.com/aglose/apksim) (Apache 2.0) runs the same APKs
through the **real AOSP Android framework** on a JVM (DEX→JVM translation,
Robolectric shadows, ELF loader/bionic shim, Metal AGSL rendering). Because
it does not reimplement the framework, its rendering is effectively ground
truth for what ovelo should produce. Install: `brew install apksim` or build
from source.

Caveats:

- apksim's DEX→JVM translation fails on some heavily R8-obfuscated apps
  (e.g. june crashes with `NoSuchMethodError` on koin). ovelo's interpreter
  does not have this failure class — the oracle is complementary, not
  universal.
- apksim runs at device resolution **822x1782 @ density 2**; ovelo surfaces
  render at logical resolution (e.g. 360x780). Scale before comparing.

## Capturing ground truth

`tools/apksim-oracle.py` is a self-contained client for apksim's TCP control
protocol:

```sh
python3 tools/apksim-oracle.py app.apk --port 7410 \
    --drive 'settle 6000' \
    --shot /tmp/truth.png \
    --viewtree /tmp/truth-tree.txt
```

Useful control commands: `settle MS`, `shot FILE.png`, `viewtree FILE`
(exact frames of every view — the measurement oracle), `nodes` (compose
semantics), `tap X Y` (device pixels), `tap-text TEXT`, `quit`.

The first launch per APK builds caches and is slow; later launches are warm.

## Capturing ovelo's surface

The input script supports `shot FILE.png` (added for exactly this purpose):

```
8000 shot /tmp/ovelo.png
```

This writes the **bare guest surface** as PNG — logical resolution, no
window chrome, no macOS title bar. Compare surface-to-surface, not
screenshot-to-screenshot: `screencapture -l<wid>` output includes window
decorations and scaling noise that hide real fidelity differences.

If the guest is idle (no new frames), the capture falls back to the newest
presented frame, so `shot` never hangs.

## The comparison workflow

1. Capture truth: `apksim-oracle.py app.apk --shot truth.png --viewtree truth-tree.txt`
2. Capture ovelo: input script `shot`, or both surfaces at matched states
   (same dialog dismissed, same page).
3. Scale the truth image to ovelo's logical width and compare side by side.
4. For measurement/layout divergence, diff the view trees:
   `viewtree` (apksim, exact frames) vs `dumpview` (ovelo, logical frames).
   The first frame that diverges localizes the defect — this is how the
   0dp measurement root cause was found (the Material bottom-navigation
   indicator is `0dp x 0dp` in XML; ovelo measured 0dp children as
   AT_MOST-full, inflating the nav to the whole screen height).

## Fidelity honesty rules

- A function working is not fidelity. Claims about visual correctness need
  pixel evidence from this workflow, not eyeballing.
- Note every divergence explicitly in compat rows: missing icons, wrong
  positions, clipped text, wrong colors.
- Vector icons (compose `ImageVector` AND classic vector drawables) are a
  known ovelo gap — check the icon row before anything else.
