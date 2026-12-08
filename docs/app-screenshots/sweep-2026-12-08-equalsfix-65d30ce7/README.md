# Sweep 2026-12-08 (post equals-recursion fix, commit 65d30ce7)

157-app sweep (fdroid excluded) after the equals content-comparison recursion fix
(docs/investigating.md cont.602). Per-app capture sizes in results.txt.

Distribution matches the pre-fix baseline exactly: 102 render (>20KB), 33 small,
18 tiny, 2 no-capture — ZERO regressions. The equals fix's impact is in deeper
behavior (worker completion, as proven by the F-Droid end-to-end sync) rather
than initial captures, since most affected apps are compose-based with their
own blocking leaves (coroutine completion, parallel-owned).

game2048's 16836->13077 is NOT a regression: the same value appears in the
pre-fix gmodern sweep — the app's cold-boot rendering is flaky run-to-run.
Largest renders: buses 492KB, noirgym 377KB, melodeon 375KB, accordion 364KB,
sixshooter 296KB, torchclient 186KB, opensudoku 85KB, print 77KB.
