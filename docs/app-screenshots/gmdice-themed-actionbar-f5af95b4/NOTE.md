# de.duenndns.gmdice — theme-colored action bar

git: f5af95b4fed791cc8a4f6de564d3b8ea0952de24
date: 2026-12-08

Design-diff-driven fix: F-Droid ground truth shows the app bar in
GMTheme green; ovelo painted hard-coded #222222. The decor now resolves
colorPrimary against the activity theme with a platform-attr fallback
(legacy themes define it under android:0x01010433, not the app
namespace). comparison-before.png is the pre-fix side-by-side that
exposed the delta; screen.png is post-fix — bar is green like the
reference. Remaining known gaps vs reference: dice button row measure
collapse, button background tints, title text backdrop artifact.
