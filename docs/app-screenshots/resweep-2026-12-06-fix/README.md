# Re-sweep of PARTIAL/FAIL apps — 2026-12-06 evening (post thread-id composition fix)

45-second launch re-sweep of the 28 PARTIAL/FAIL apps from the morning sweep,
run on the branch carrying main's cont.452 thread-id composition root fix
(merge commit eff82b28 + crypto chain through a06c2a29).

Verdicts (visual review; variance heuristics proved useless because the phone
frame dominates the crop — manual classification only):

| package | morning verdict | evening result |
|---|---|---|
| com.torchclient.game | PARTIAL | **IMPROVED** — full Minecraft-style game menu renders (logo, Multiplayer/Options/Quit, Edit Profile); landscape window overflows the phone frame |
| com.github.premnirmal.tickerwidget | PARTIAL | renders Stocks title + bottom nav (Watchlist/Trending/Widgets/Settings); content empty pending network |
| com.zoffcc.applications.cpuspy | PARTIAL | renders Time In State / Kernel Info tabs + a correct-platform error (no /proc states on macOS) |
| eu.veldsoft.hungarian.rings | PARTIAL | splash/book content renders (was launch-timeout) |
| dev.scarf.gc | PARTIAL | unchanged — "Pin gc" field renders, mostly blank |
| com.tananaev.calculator | PARTIAL | grey content with "Calculator Notification" title — degraded/no better |
| anupam.acrylic | FAIL-blank | still white-blank |
| im.vector.app | FAIL-blank | still white-blank |
| org.totschnig.myexpenses | FAIL-blank | blank at 45s — but proven rendering at 90s+ in the morning triage; timeout artifact, not a regression |
| exe.bbllw8.anemo | FAIL-blank | unchanged (DocumentsUI dependency — deferred, see compat.md) |
| de.stefan_oltmann.kaesekaestchen | FAIL-blank | unchanged |
| app.simple.felicity | FAIL-crash | unchanged |

Headline: no regressions observed from the composition root fix; torchclient is
the clearest conversion. Element (im.vector.app) — a famous-app target — stays
blank and is a priority investigation candidate along with the F-Droid feed.
