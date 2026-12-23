# App screenshot regression record

Per request: every meaningful render state gets a screenshot here together
with the git hash it was captured at, so regressions can be spotted and
bisected instead of rediscovered.

## Format

- File name: `<package>-<yyyy-mm-dd>-<short-state>.png`
- The index below records: package, capture date, **git hash the runtime
  was built from**, and the observed state.
- When an app regresses, add the new capture with `-regressed` in the
  name and keep the older working capture — the pair plus the hash range
  is the bisect input.
- Captures are cropped to the app window; full-desktop noise is trimmed.

## Index

| Package | Date | Git hash | State |
| `org.fossify.math` | 2026-11-25 | `35f2acf89` | interactive calculator — 7+2=9 computed end-to-end via semantic taps; getContext catch-all conversion (assets/org.fossify.math-interactive-35f2acf89.png) |
| `org.fossify.gallery` | 2026-11-25 | `35f2acf89` | 4721 colors — folder grid with labels rendering; layout overlap caveats (assets/org.fossify.gallery-35f2acf89.png) |
| `org.fossify.contacts` | 2026-11-25 | `35f2acf89` | 864 colors — search bar, empty state, FABs, bottom nav (assets/org.fossify.contacts-35f2acf89.png) |
| `com.saiga.find.messagefinder` | 2026-11-25 | `35f2acf89` | 10840 colors — full onboarding high fidelity after getContext fix (assets/com.saiga.find.messagefinder-getcontext-fix-35f2acf89.png) |
| `com.otpextractor.secureotp` | 2026-12-10 | `e2983fec` | rich 1752 colors — census zero was probe-collision artifact, re-probe confirms dense rendering (assets/secureotp-rich-e2983fec.png) |
| `nya.kitsunyan.foxydroid` | 2026-12-10 | `f30af99d2` | **APP LIST RESTORED** — full F-Droid index chain works end-to-end: 18.6MB download, jar signature verification (verify_v1), jackson parse, sqlite merge, validation, commit (5116 products), list renders with icons/versions/descriptions (nya.kitsunyan.foxydroid/list-restored-f30af99d2.png) |
| `com.thirtydegreesray.openhub` | 2026-12-11 | `pending-overload-fix` | login screen renders after reference-aware overload resolution fixed greenDAO schema creation (was: crash in onCreate, zero tables) (com.thirtydegreesray.openhub-login-overload-fix.png) |
| `de.nulide.shiftcal` | 2026-12-23 | `fec55db24` | **0dp measurement fix** — bottom nav correct height (74px vs truth 70px), CoordinatorLayout 700px restored, toolbar+tab labels structured; MonthCal content still collapsed (separate lane), icons missing (vector lane) (de.nulide.shiftcal-2026-12-23-0dp-fix.png) |
| `org.schabi.newpipe` | 2026-12-23 | `fec55db24` | live feed fully renders post-0dp-fix — thumbnails, titles, view counts, LIVE badges, red theme header (org.schabi.newpipe-2026-12-23-0dp-fix.png) |
|---------|------|----------|-------|
| sweep-2026-12-06 (87 apps) | 2026-12-06 | `b5dcac15` | full-store launch sweep: 58 PASS / 21 PARTIAL / 8 FAIL — see `sweep-2026-12-06/README.md` + `results.txt` + per-app JPEGs |
| `org.schabi.kiba` | 2026-12-09 | `ea9b4bdb` | game board renders — green piece grid in cross formation + red capture markers; custom-drawn board correct |
| `com.vonglasow.michael.qz` | 2026-12-09 | `ea9b4bdb` | **real DB rows end-to-end** — titles "Marijampolė → Vilnius" etc from 96MB HSQLDB after readLine + ArrayAdapter backing fixes; minor left-edge overlap leaf remains |
| `org.fdroid.fdroid` | 2026-12-06 | `dc8b2efe` | **REGRESSED** — scaffold only (title bar + bottom nav); feed content empty. Historical: full Discover feed with rows + Coil icons + working search verified around 2026-12-03/04 era (see commit range `31d62a3a`..`4037ca02` and compat.md). Root cause under active investigation: repoCountDownLatch never counts down — RepoManager init coroutine stalls inside Room blocking-DAO runBlocking path |
| `org.schabi.newpipe` | 2026-12-06 | `dc8b2efe` | **REGRESSED** — chrome + tab icons render, feed area empty red. Historical: Live tab listed real Innertube videos with thumbnails (compat.md) |
| `org.wikipedia` | 2026-12-06 | `dc8b2efe` | partial — Community/For you tabs + descriptive text render; feed cards empty |
| `org.tasks` | 2026-12-06 | `dc8b2efe` | onboarding renders fully (logo, Add account, Continue without sync, Import backup) |
| `org.fossify.calendar` | 2026-12-06 | `dc8b2efe` | month view renders fully — day grid, weekday headers, week numbers, navigation |
| `org.fdroid.fdroid` | 2026-12-06 | `f883ac7e` | **FEED WITH REAL ICONS** — carousels render with Coil-loaded network icons end-to-end (icons need LocalizedFile rows; host-imported). Non-BMP localized text still crashes the parse (isolated, root cause open) — real-update chain blocked on it |
| `ca.leradar.app` | 2026-12-10 | `d50eb564` | full French student-news feed — photo header, radio player card, live weather chips, real network articles with images, bottom nav; 49,409 colors (`ca.leradar.app-2026-12-10-full-feed.png`) |
| `com.simonimal.minimalcurconv` | 2026-12-10 | `dd2126d5` | full converter form — action bar, labeled inputs with hints, stadium buttons; 835 colors (`com.simonimal.minimalcurconv-2026-12-10-form.png`) |
| `eu.woshicado.circletoshare` | 2026-12-10 | `86c75d60` | full setup-instructions page — typography, stadium buttons, dynamic state text; 871 colors (`eu.woshicado.circletoshare-2026-12-10-setup.png`) |
| `io.github.kennethchoinfosec.haven` | 2026-12-10 | `82d46f56` | onboarding renders — icon, typography, paragraphs; 1404 colors (`io.github.kennethchoinfosec.haven-2026-12-10-onboarding.png`) |
| `cz.kyblsoft.meshcore.signaltester` | 2026-12-10 | `82d46f56` | **dense full UI** — connection buttons, spinners, slider, counters, collapsible sections; 3046 colors (`cz.kyblsoft.meshcore.signaltester-2026-12-10-full-ui.png`) |
| `ar.kevinroberts.nicotind` | 2026-12-10 | `061e1e14` | **full login UI** — gradient bg, elevated card, fields, gradient button; 17633 colors (`ar.kevinroberts.nicotind-2026-12-10-login.png`) |
| `com.rabbitcompany.passky` | 2026-12-10 | `061e1e14` | full dark-theme login after getResourcesForApplication object-overload fix; 1460 colors (`com.rabbitcompany.passky-2026-12-10-login.png`) |
| `com.StudyDesk.app` | 2026-12-10 | `061e1e14` | renders 3360 colors with 40s boot budget (`com.StudyDesk.app-2026-12-10-unlocked.png`) |
| `com.fm619.paperphoneplus` | 2026-12-10 | `061e1e14` | renders 8662 colors with 40s boot budget (`com.fm619.paperphoneplus-2026-12-10-unlocked.png`) |
| `com.jstappdev.e6bflightcomputer` | 2026-12-10 | `061e1e14` | renders 1091 colors with 40s boot budget (`com.jstappdev.e6bflightcomputer-2026-12-10-unlocked.png`) |
| `com.powerje.nyan` | 2026-12-10 | `985c107e` | starfield renders (305 colors) — animated star field + Settings button (`com.powerje.nyan-2026-12-10-starfield.png`) |
| `com.ticktock.app` | 2026-12-10 | `985c107e` | rich rendering unlocked (1012 colors) — same getClass fix (`com.ticktock.app-2026-12-10-unlocked.png`) |
| `com.al.countforme` | 2026-12-10 | `985c107e` | **full Material UI unlocked** — phases screen with mode spinner, time fields, START button, bottom nav (`com.al.countforme-2026-12-10-phases-ui.png`); was blank-app pool, fixed by getClass non-dex-type fallback |
 **FEED RENDERS** — Discover carousels (New apps / Recently updated / Most downloaded) compose with real app names end-to-end (molecule→collectAsState chain works after the GC frame-rooting fix); app icons not yet drawn (Coil image loading outstanding). Data via host-side import of the fully-downloaded 76MB index — see investigating.md cont.344 |
| `org.fdroid.fdroid` | 2026-12-06 | `1fb62bf2` | **progress** — "Fetching app repositories…" state reached after the consumeKeyString lexer infinite-loop fix (was: blank feed area); index sync itself blocked on WorkManager dispatch — see investigating.md cont.342+ |
| `org.wikipedia` | 2026-12-06 | `8fc50113` | Community/For you tabs + EN selector + community description card render (advanced vs `dc8b2efe`); feed cards still empty — network/coroutine layer |
| `org.schabi.newpipe` | 2026-12-06 | `8fc50113` | toolbar + tab icons render; content area solid brand-red, no feed — no network attempted |

## Historical anchors (no captures survive — /tmp wiped)

- 2026-12-03/04 era (`31d62a3a`, `4037ca02` and neighbors): F-Droid full
  Discover feed with real repo metadata + network-loaded icons; NewPipe
  Live tab with real thumbnails. Both regressed since — bisect range is
  roughly `4037ca02..dc8b2efe`.
- timedsilence (de.felixnuesse.timedsilence): 881 colors, onboarding vector illustration renders inside ViewPager — window-token attachment-timing fix closed the multi-week leaf (assets/timedsilence-fixed.png, git de72630f)
- qz boot2 persistence: 393 colors with real data rows across reboot (assets/qz-boot2-persist.png, git e1345bd9)
- census wave41: 30 random apps, rich=8 mid=9 sparse=10 zeros all timing artifacts (census41.txt, git 1a5e14f6)
- census wave42: 24 random, rich=9 mid=7 sparse=7 zero=1(dialog-gated) (census42.txt, git a345fd02); teatimer rich-but-duplicating evidence (assets/teatimer-c42.png)
- qz truth comparison: F-Droid reference vs our render, quantified deltas (assets/qz-truth-compare-v2.png, git a8771247)

| gmdice truth-compare | assets/gmdice-truth-compare.png | F-Droid reference (left) vs ovelo capture (right): green appbar + gear/overflow, dark theme, bottom colored dice-button row (3D20/1d20/1d6/1d6+4/...) all structurally matching; differences are roll-history state (reference shows post-roll rows) and button corner radius/margins. ref_colors=4884 cap=1158 |
| countforme truth-compare | assets/countforme-truth-compare.png | F-Droid reference vs ovelo: dark teal-accent theme, bottom nav (Timers/Phases/Cadence), settings gear, form rows with time chips, START button all present and correctly styled; ovelo lands on Phases tab with default values vs reference's configured Timers tab. ref_colors=7590 cap=1282 |
| census43 | census43.txt | random-24 wave: no zeros; high-density (400+) 7 apps incl. gtfsrealtimemap 1708, contactsimport 1360, minesweeper 895; low end are GL/WebView apps (shatteredpixeldungeon, fennec) |
| census44 | census44.txt | random-24 wave: 2 true zeros verified — shizuwall is Shizuku-service-dependent (out of scope, needs device privilege service), notificationalerter stalls pre-onCreate (zero-callback boot, recorded); high-density appstow 1547, convertisseureurofranc 875 |
| chessclock truth-compare | assets/chessclock-truth-compare.png | F-Droid reference vs ovelo: two-panel clock layout with big digits, Moves counter, divider all structurally correct; real fidelity gap found — reference renders top player time ROTATED 180° (opponent-facing) while ovelo renders upright (view rotation not applied); green active-panel and in-game states are state differences not bugs. ref_colors=1320 cap=456 |
| truth batch1 (downgrader/pilaga/mini) | assets/truth-batch1.png | offline comparisons from census captures: downgrader — layout present but appbar theme color wrong (white vs blue) and CHOOSE APK button missing; pilaga — welcome screen correct for first-run state (reference shows keyboard-active state); calliope.mini — MAJOR gap: colorful tile grid (9908 ref colors) renders nearly blank (226) with only the logo, tile images/text missing |
| mediaphone truth-compare | assets/mediaphone-truth-compare.png | orange appbar + overflow correct, empty-state text correct, FAB position/color correct — reference shows populated narrative grid (state difference, requires user interaction); empty-state fidelity confirmed |
| amsprung truth-compare | assets/amsprung-truth-compare.png | offline comparison from harvest batch |
| gardine truth-compare | assets/gardine-truth-compare.png | offline comparison from harvest batch |
| census45 | census45.txt | random-24 wave: zero:2 (sai.fdroid split-installer + shizuwall shizuku-dependent) low:5 mid:8 high:9 — geojoystick 1640, tessel 1731, livetempo 660, projectlaogai 630 |
| tarnhelm truth-compare | assets/tarnhelm-truth-compare.png | structure fully correct (rows/icons/texts incl. live status string) but rounded-card fills rasterize as black streaked blobs — concrete rasterization defect isolated, cont.961 |
| murinelauncher truth-compare | assets/murinelauncher-truth-compare.png | offline comparison from harvest batch |
| truth batch2 (7 apps) | assets/statefulspeedometer-truth-compare.png | offline batch from existing census captures: statefulspeedometer renders settings rows/dividers/typography correctly incl. correct GPS-unavailable red banner behavior; additional comparisons in assets/{basque,clock,nitterizemelite,DartChecker,clicc,smokingtracker}-truth-compare.png |
| librecontactsbackup truth-compare | assets/librecontactsbackup-truth-compare.png | compose rows fully materialize (texts/values/links all correct) but dark theme renders light — theme-inversion leaf, cont.966 |
| expense truth-compare | assets/expense-truth-compare.png | near-total compose collapse: only FAB correct vs rich dark dashboard reference |
| truth batch3 extras | assets/nanji-truth-compare.png | offline batch from census46 captures: mindfulscale, hebrew, app, randomname, nanji also in assets/ |
| truth batch4 (15 apps, grid_diff) | assets/flym-truth-compare.png | flym 0.206: exact teal theme match, correct onboarding render; nav buttons unstyled white circles. batch incl. vlc 0.338, kurdish 0.390, dhizuku 0.260 — cont.976 |
| `eu.veldsoft.hungarian.rings` | 2026-12-09 | `28ccad3c` | dense 5347 colors (assets/eu.veldsoft.hungarian.rings-wave53-28ccad3c.png) |
| `com.gurkenwerfer.calyx` | 2026-12-09 | `28ccad3c` | dense 2153 colors (assets/com.gurkenwerfer.calyx-wave53-28ccad3c.png) |
| `com.iceout.app` | 2026-12-09 | `28ccad3c` | dense 1962 colors (assets/com.iceout.app-wave53-28ccad3c.png) |
| `eu.veldsoft.broker` | 2026-12-09 | `28ccad3c` | REGRESSION SUSPECT: best 845 -> 216 (assets/eu.veldsoft.broker-wave53-28ccad3c-regressed.png) |
| `eu.veldsoft.hungarian.rings` | 2026-12-09 | `28ccad3c` | REGRESSION SUSPECT: best 76143 -> 5347 (assets/eu.veldsoft.hungarian.rings-wave53-28ccad3c-regressed.png) |
| `org.secuso.privacyfriendlydicer` | 2026-12-10 | `39bf1ce2` | truth-compare coverage ratio 0.96 — dice pips correct, vertical measure collapse on faces label (assets/truth-org.secuso.privacyfriendlydicer-39bf1ce2.png) |
| `net.nhiroki.bluesquarespeedometer` | 2026-12-10 | `39bf1ce2` | truth-compare — structure near-correct incl. GPS-absent banner; missing Digital Speedometer button (assets/truth-net.nhiroki.bluesquarespeedometer-39bf1ce2.png) |
| `app.fedilab.mobilizon` | 2026-12-09 | `3e0d7e00` | dense 6567 colors (assets/app.fedilab.mobilizon-wave54-3e0d7e00.png) |
| `ca.vaults.randomlydie` | 2026-12-09 | `3e0d7e00` | dense 1511 colors (assets/ca.vaults.randomlydie-wave54-3e0d7e00.png) |
| `com.chesire.nekome` | 2026-12-09 | `3e0d7e00` | dense 1251 colors (assets/com.chesire.nekome-wave54-3e0d7e00.png) |
| `cat.pantsu.nyaapantsu` | 2026-12-09 | `ced8e5cc` | dense 6571 colors (assets/cat.pantsu.nyaapantsu-wave56-ced8e5cc.png) |
| `org.fossify.musicplayer` | 2026-12-09 | `ced8e5cc` | dense 845 colors (assets/org.fossify.musicplayer-wave56-ced8e5cc.png) |
| `dev.konraditurbe.osmosis` | 2026-12-09 | `ced8e5cc` | dense 817 colors (assets/dev.konraditurbe.osmosis-wave56-ced8e5cc.png) |
| `com.tasomaniac.openwith.floss` | 2026-12-09 | `ced8e5cc` | REGRESSION SUSPECT: best 3792 -> 227 (assets/com.tasomaniac.openwith.floss-wave56-ced8e5cc-regressed.png) |
| `org.billthefarmer.melodeon` | 2026-12-09 | `65043149` | dense 19093 colors (assets/org.billthefarmer.melodeon-wave57-65043149.png) |
| `com.smorgasbork.hotdeath` | 2026-12-09 | `65043149` | dense 2154 colors (assets/com.smorgasbork.hotdeath-wave57-65043149.png) |
| `co.garmax.materialflashlight` | 2026-12-09 | `65043149` | dense 1492 colors (assets/co.garmax.materialflashlight-wave57-65043149.png) |
| `io.github.cinocinorob.gruzzolo` | 2026-12-09 | `44ee6b75` | dense 17777 colors (assets/io.github.cinocinorob.gruzzolo-wave58-44ee6b75.png) |
| `com.bombfork.opensecretsanta` | 2026-12-09 | `44ee6b75` | dense 2439 colors (assets/com.bombfork.opensecretsanta-wave58-44ee6b75.png) |
| `org.ghostrain` | 2026-12-09 | `44ee6b75` | dense 1161 colors (assets/org.ghostrain-wave58-44ee6b75.png) |
| `org.fossify.gallery` | 2026-12-09 | `87932bb4` | dense 2680 colors (assets/org.fossify.gallery-wave59-87932bb4.png) |
| `org.scoutant.blokish` | 2026-12-09 | `87932bb4` | dense 2298 colors (assets/org.scoutant.blokish-wave59-87932bb4.png) |
| `com.quaap.phonefonefun` | 2026-12-09 | `87932bb4` | dense 1706 colors (assets/com.quaap.phonefonefun-wave59-87932bb4.png) |
| `dk.dustytales.sixshooter` | 2026-12-09 | `46ba179d` | dense 18585 colors (assets/dk.dustytales.sixshooter-wave60-46ba179d.png) |
| `com.santiagorodriguez.countaway` | 2026-12-09 | `46ba179d` | dense 5725 colors (assets/com.santiagorodriguez.countaway-wave60-46ba179d.png) |
| `app.tally.expenses` | 2026-12-09 | `46ba179d` | dense 2281 colors (assets/app.tally.expenses-wave60-46ba179d.png) |
| `io.github.patrickric.connectfourstudio` | 2026-12-09 | `2057cb91` | dense 2094 colors (assets/io.github.patrickric.connectfourstudio-wave61-2057cb91.png) |
| `dev.alcini.cprbeat` | 2026-12-09 | `2057cb91` | dense 1221 colors (assets/dev.alcini.cprbeat-wave61-2057cb91.png) |
| `org.fossify.voicerecorder` | 2026-12-09 | `2057cb91` | dense 769 colors (assets/org.fossify.voicerecorder-wave61-2057cb91.png) |
| `org.billthefarmer.buses` | 2026-12-09 | `33b30987` | dense 1510 colors (assets/org.billthefarmer.buses-wave62-33b30987.png) |
| `at.tomtasche.reader` | 2026-12-09 | `33b30987` | dense 1259 colors (assets/at.tomtasche.reader-wave62-33b30987.png) |
| `de.duenndns.gmdice` | 2026-12-09 | `33b30987` | dense 1205 colors (assets/de.duenndns.gmdice-wave62-33b30987.png) |
| `me.lecaro.breakout` | 2026-12-09 | `49b17d39` | dense 3084 colors (assets/me.lecaro.breakout-wave63-49b17d39.png) |
| `app.rapidsplit` | 2026-12-09 | `49b17d39` | dense 2816 colors (assets/app.rapidsplit-wave63-49b17d39.png) |
| `com.beemdevelopment.aegis` | 2026-12-09 | `49b17d39` | dense 1525 colors (assets/com.beemdevelopment.aegis-wave63-49b17d39.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-09 | `f7d618a8` | dense 42844 colors (assets/io.github.jens_3.socialdeductiongame-wave64-f7d618a8.png) |
| `eu.veldsoft.house.of.cards` | 2026-12-09 | `f7d618a8` | dense 5909 colors (assets/eu.veldsoft.house.of.cards-wave64-f7d618a8.png) |
| `eu.veldsoft.hungarian.rings` | 2026-12-09 | `f7d618a8` | dense 5347 colors (assets/eu.veldsoft.hungarian.rings-wave64-f7d618a8.png) |
| `de.huepping.wortmuehle` | 2026-12-09 | `4dc28ff4` | dense 2018 colors (assets/de.huepping.wortmuehle-wave65-4dc28ff4.png) |
| `eu.siacs.conversations` | 2026-12-09 | `4dc28ff4` | dense 1955 colors (assets/eu.siacs.conversations-wave65-4dc28ff4.png) |
| `de.schildbach.oeffi` | 2026-12-09 | `4dc28ff4` | dense 1843 colors (assets/de.schildbach.oeffi-wave65-4dc28ff4.png) |
| `org.wikipedia` | 2026-12-09 | `3910bd5d` | dense 38131 colors (assets/org.wikipedia-wave66-3910bd5d.png) |
| `eu.veldsoft.tuty.fruty.slot` | 2026-12-09 | `3910bd5d` | dense 26615 colors (assets/eu.veldsoft.tuty.fruty.slot-wave66-3910bd5d.png) |
| `org.billthefarmer.accordion` | 2026-12-09 | `3910bd5d` | dense 18458 colors (assets/org.billthefarmer.accordion-wave66-3910bd5d.png) |
| `zatrit.skinbread` | 2026-12-09 | `3910bd5d` | REGRESSION SUSPECT: best 346 -> 119 (assets/zatrit.skinbread-wave66-3910bd5d-regressed.png) |
| `org.moire.opensudoku` | 2026-12-09 | `5e08eb38` | dense 8694 colors (assets/org.moire.opensudoku-wave67-5e08eb38.png) |
| `app.solyto` | 2026-12-09 | `5e08eb38` | dense 4230 colors (assets/app.solyto-wave67-5e08eb38.png) |
| `eu.veldsoft.colors.overflow` | 2026-12-09 | `5e08eb38` | dense 1277 colors (assets/eu.veldsoft.colors.overflow-wave67-5e08eb38.png) |
| `eu.veldsoft.svarka.odds.calculator` | 2026-12-09 | `ff6284b2` | dense 11826 colors (assets/eu.veldsoft.svarka.odds.calculator-wave68-ff6284b2.png) |
| `com.alaskalinuxuser.justchess` | 2026-12-09 | `ff6284b2` | dense 2697 colors (assets/com.alaskalinuxuser.justchess-wave68-ff6284b2.png) |
| `io.github.jeffin_v.apiflow` | 2026-12-09 | `ff6284b2` | dense 1900 colors (assets/io.github.jeffin_v.apiflow-wave68-ff6284b2.png) |
| `org.fdroid.fdroid` | 2026-12-09 | `ff6284b2` | REGRESSION SUSPECT: best 668 -> 103 (assets/org.fdroid.fdroid-wave68-ff6284b2-regressed.png) |
| `com.kingalex.kingpong` | 2026-12-09 | `563c17ae` | dense 2287 colors (assets/com.kingalex.kingpong-wave69-563c17ae.png) |
| `uscartools.USTravelConverter` | 2026-12-09 | `563c17ae` | dense 1266 colors (assets/uscartools.USTravelConverter-wave69-563c17ae.png) |
| `de.koelle.christian.trickytripper` | 2026-12-09 | `563c17ae` | dense 761 colors (assets/de.koelle.christian.trickytripper-wave69-563c17ae.png) |
| `com.jacquesb.planetario_a` | 2026-12-09 | `cb62205d` | dense 16514 colors (assets/com.jacquesb.planetario_a-wave70-cb62205d.png) |
| `de.cyberit.wasgeht` | 2026-12-09 | `cb62205d` | dense 2360 colors (assets/de.cyberit.wasgeht-wave70-cb62205d.png) |
| `com.theforeveriris.simplevoicetool` | 2026-12-09 | `cb62205d` | dense 2072 colors (assets/com.theforeveriris.simplevoicetool-wave70-cb62205d.png) |
| `com.stoptheballs` | 2026-12-09 | `be01acac` | dense 10732 colors (assets/com.stoptheballs-wave71-be01acac.png) |
| `timur.webrtc.check` | 2026-12-09 | `be01acac` | dense 7439 colors (assets/timur.webrtc.check-wave71-be01acac.png) |
| `com.jakubhlavacek.gtfsrealtimemap` | 2026-12-09 | `be01acac` | dense 1708 colors (assets/com.jakubhlavacek.gtfsrealtimemap-wave71-be01acac.png) |
| `com.alexcantini.blockstv` | 2026-12-09 | `f54dfeeb` | dense 88102 colors (assets/com.alexcantini.blockstv-wave72-f54dfeeb.png) |
| `com.zaelio.app` | 2026-12-09 | `f54dfeeb` | dense 943 colors (assets/com.zaelio.app-wave72-f54dfeeb.png) |
| `io.keepalive.android` | 2026-12-09 | `f54dfeeb` | dense 843 colors (assets/io.keepalive.android-wave72-f54dfeeb.png) |
| `org.blitzortung.android.app` | 2026-12-09 | `c23d11bb` | dense 1049 colors (assets/org.blitzortung.android.app-wave73-c23d11bb.png) |
| `com.autismprime.krassesSpiel` | 2026-12-09 | `c23d11bb` | dense 540 colors (assets/com.autismprime.krassesSpiel-wave73-c23d11bb.png) |
| `fr.byped.bwarearea` | 2026-12-09 | `c23d11bb` | dense 534 colors (assets/fr.byped.bwarearea-wave73-c23d11bb.png) |
| `org.dkf.jmule` | 2026-12-09 | `c23d11bb` | REGRESSION SUSPECT: best 901 -> 107 (assets/org.dkf.jmule-wave73-c23d11bb-regressed.png) |
| `x653.bullseye` | 2026-12-09 | `dbc160a8` | dense 9490 colors (assets/x653.bullseye-wave74-dbc160a8.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-09 | `dbc160a8` | dense 4087 colors (assets/com.kingalexgilbert.kingpost-wave74-dbc160a8.png) |
| `com.quaap.dodatheexploda` | 2026-12-09 | `dbc160a8` | dense 4034 colors (assets/com.quaap.dodatheexploda-wave74-dbc160a8.png) |
| `com.qralarm.app` | 2026-12-09 | `92ea79d7` | dense 734 colors (assets/com.qralarm.app-wave75-92ea79d7.png) |
| `org.sensors2.osc` | 2026-12-09 | `92ea79d7` | dense 684 colors (assets/org.sensors2.osc-wave75-92ea79d7.png) |
| `org.asafonov.spass` | 2026-12-09 | `92ea79d7` | dense 642 colors (assets/org.asafonov.spass-wave75-92ea79d7.png) |
| `com.anysoftkeyboard.languagepack.indonesian` | 2026-12-09 | `832e2d8d` | dense 3935 colors (assets/com.anysoftkeyboard.languagepack.indonesian-wave76-832e2d8d.png) |
| `com.cityzen.cityzen` | 2026-12-09 | `832e2d8d` | dense 3477 colors (assets/com.cityzen.cityzen-wave76-832e2d8d.png) |
| `io.github.kennethchoinfosec.haven` | 2026-12-09 | `832e2d8d` | dense 1404 colors (assets/io.github.kennethchoinfosec.haven-wave76-832e2d8d.png) |
| `ru.ifproject.android.afr` | 2026-12-09 | `61ce9f63` | dense 2153 colors (assets/ru.ifproject.android.afr-wave77-61ce9f63.png) |
| `com.iceout.app` | 2026-12-09 | `61ce9f63` | dense 1962 colors (assets/com.iceout.app-wave77-61ce9f63.png) |
| `com.anysoftkeyboard.languagepack.dutch_oss` | 2026-12-09 | `61ce9f63` | dense 1159 colors (assets/com.anysoftkeyboard.languagepack.dutch_oss-wave77-61ce9f63.png) |
| `eu.mokrzycki.learndigits` | 2026-12-09 | `61ce9f63` | REGRESSION SUSPECT: best 296 -> 105 (assets/eu.mokrzycki.learndigits-wave77-61ce9f63-regressed.png) |
| `de.chadenas.cpudefense` | 2026-12-09 | `c45f7579` | dense 3534 colors (assets/de.chadenas.cpudefense-wave78-c45f7579.png) |
| `com.anysoftkeyboard.theme.classic_pc` | 2026-12-09 | `c45f7579` | dense 2476 colors (assets/com.anysoftkeyboard.theme.classic_pc-wave78-c45f7579.png) |
| `deltazero.amarok.foss` | 2026-12-09 | `c45f7579` | dense 838 colors (assets/deltazero.amarok.foss-wave78-c45f7579.png) |
| `org.afrikalan.tuxmath` | 2026-12-09 | `2b051240` | dense 50666 colors (assets/org.afrikalan.tuxmath-wave79-2b051240.png) |
| `io.github.hathibelagal.mykanji` | 2026-12-09 | `2b051240` | dense 5269 colors (assets/io.github.hathibelagal.mykanji-wave79-2b051240.png) |
| `pc.javier.seguime` | 2026-12-09 | `2b051240` | dense 2652 colors (assets/pc.javier.seguime-wave79-2b051240.png) |
| `com.serwylo.babybook` | 2026-12-09 | `2b051240` | REGRESSION SUSPECT: best 791 -> 224 (assets/com.serwylo.babybook-wave79-2b051240-regressed.png) |
| `info.guardianproject.ripple` | 2026-12-09 | `50de4be2` | dense 945 colors (assets/info.guardianproject.ripple-wave80-50de4be2.png) |
| `de.markusfisch.android.screentime` | 2026-12-09 | `50de4be2` | dense 733 colors (assets/de.markusfisch.android.screentime-wave80-50de4be2.png) |
| `com.anysoftkeyboard.languagepack.icelandic` | 2026-12-09 | `50de4be2` | dense 568 colors (assets/com.anysoftkeyboard.languagepack.icelandic-wave80-50de4be2.png) |
| `de.kaffeemitkoffein.feinstaubwidget` | 2026-12-09 | `80bfeb87` | dense 21044 colors (assets/de.kaffeemitkoffein.feinstaubwidget-wave81-80bfeb87.png) |
| `com.asdoi.gymwen` | 2026-12-09 | `80bfeb87` | dense 4856 colors (assets/com.asdoi.gymwen-wave81-80bfeb87.png) |
| `com.otpextractor.secureotp` | 2026-12-09 | `80bfeb87` | dense 1963 colors (assets/com.otpextractor.secureotp-wave81-80bfeb87.png) |
| `com.halftab.breakthrough` | 2026-12-09 | `1ebacc79` | dense 2125 colors (assets/com.halftab.breakthrough-wave82-1ebacc79.png) |
| `italian.said.fran.theitaliansaid` | 2026-12-09 | `1ebacc79` | dense 1954 colors (assets/italian.said.fran.theitaliansaid-wave82-1ebacc79.png) |
| `com.k2040.geojoystick` | 2026-12-09 | `1ebacc79` | dense 1640 colors (assets/com.k2040.geojoystick-wave82-1ebacc79.png) |
| `org.freemaps.datum` | 2026-12-09 | `32eb6981` | dense 24403 colors (assets/org.freemaps.datum-wave83-32eb6981.png) |
| `io.nandandesai.privacybreacher` | 2026-12-09 | `32eb6981` | dense 1368 colors (assets/io.nandandesai.privacybreacher-wave83-32eb6981.png) |
| `com.al.countforme` | 2026-12-09 | `32eb6981` | dense 1282 colors (assets/com.al.countforme-wave83-32eb6981.png) |
| `com.github.niccokunzmann.hanumanchalisa` | 2026-12-09 | `9b635595` | dense 186899 colors (assets/com.github.niccokunzmann.hanumanchalisa-wave84-9b635595.png) |
| `com.sbv.linkdroid` | 2026-12-09 | `9b635595` | dense 2550 colors (assets/com.sbv.linkdroid-wave84-9b635595.png) |
| `com.librelynx.lite` | 2026-12-09 | `9b635595` | dense 1949 colors (assets/com.librelynx.lite-wave84-9b635595.png) |
| `com.covertwogames.dozeoff.foss` | 2026-12-09 | `52ddd50e` | dense 1050 colors (assets/com.covertwogames.dozeoff.foss-wave85-52ddd50e.png) |
| `v4lpt.vpt.pwg` | 2026-12-09 | `52ddd50e` | dense 1019 colors (assets/v4lpt.vpt.pwg-wave85-52ddd50e.png) |
| `com.kolloware.hypezigapp` | 2026-12-09 | `52ddd50e` | dense 854 colors (assets/com.kolloware.hypezigapp-wave85-52ddd50e.png) |
| `eu.quelltext.memory` | 2026-12-09 | `a1cfcbfc` | dense 7494 colors (assets/eu.quelltext.memory-wave86-a1cfcbfc.png) |
| `com.anysoftkeyboard.theme.three_d` | 2026-12-09 | `a1cfcbfc` | dense 2040 colors (assets/com.anysoftkeyboard.theme.three_d-wave86-a1cfcbfc.png) |
| `com.oriondev.moneywallet` | 2026-12-09 | `a1cfcbfc` | dense 1436 colors (assets/com.oriondev.moneywallet-wave86-a1cfcbfc.png) |
| `com.supershopaholic` | 2026-12-09 | `7a3fcbbe` | dense 4637 colors (assets/com.supershopaholic-wave87-7a3fcbbe.png) |
| `ua.com.radiokot.lnaddr2invoice` | 2026-12-09 | `7a3fcbbe` | dense 2239 colors (assets/ua.com.radiokot.lnaddr2invoice-wave87-7a3fcbbe.png) |
| `com.alaskalinuxuser.rilcontrol` | 2026-12-09 | `7a3fcbbe` | dense 1743 colors (assets/com.alaskalinuxuser.rilcontrol-wave87-7a3fcbbe.png) |
| `eu.veldsoft.brainstonz` | 2026-12-09 | `d44bb880` | dense 8953 colors (assets/eu.veldsoft.brainstonz-wave88-d44bb880.png) |
| `at.h4x.awhip` | 2026-12-09 | `d44bb880` | dense 3298 colors (assets/at.h4x.awhip-wave88-d44bb880.png) |
| `starcom.snd` | 2026-12-09 | `d44bb880` | dense 1933 colors (assets/starcom.snd-wave88-d44bb880.png) |
| `eu.veldsoft.vitoshadm` | 2026-12-09 | `a7b2a050` | dense 59878 colors (assets/eu.veldsoft.vitoshadm-wave89-a7b2a050.png) |
| `org.herrlado.ask.languagepack.czech` | 2026-12-09 | `a7b2a050` | dense 5063 colors (assets/org.herrlado.ask.languagepack.czech-wave89-a7b2a050.png) |
| `com.mooneva.app` | 2026-12-09 | `a7b2a050` | dense 1899 colors (assets/com.mooneva.app-wave89-a7b2a050.png) |
| `eu.veldsoft.fish.rings` | 2026-12-09 | `15df59c8` | dense 5845 colors (assets/eu.veldsoft.fish.rings-wave90-15df59c8.png) |
| `net.opendsp.x4x4` | 2026-12-09 | `15df59c8` | dense 3466 colors (assets/net.opendsp.x4x4-wave90-15df59c8.png) |
| `com.anysoftkeyboard.languagepack.esperanto` | 2026-12-09 | `15df59c8` | dense 1159 colors (assets/com.anysoftkeyboard.languagepack.esperanto-wave90-15df59c8.png) |
| `barilyuk.mobilosignal` | 2026-12-09 | `657e0466` | dense 1797 colors (assets/barilyuk.mobilosignal-wave91-657e0466.png) |
| `com.binaryunit.aodled` | 2026-12-09 | `657e0466` | dense 1500 colors (assets/com.binaryunit.aodled-wave91-657e0466.png) |
| `com.swap.app` | 2026-12-09 | `657e0466` | dense 1396 colors (assets/com.swap.app-wave91-657e0466.png) |
| `ca.leradar.app` | 2026-12-09 | `49852f51` | dense 51877 colors (assets/ca.leradar.app-wave92-49852f51.png) |
| `net.xtlive.EDL.Dashboard` | 2026-12-09 | `49852f51` | dense 1459 colors (assets/net.xtlive.EDL.Dashboard-wave92-49852f51.png) |
| `com.subtitlescreen` | 2026-12-09 | `49852f51` | dense 639 colors (assets/com.subtitlescreen-wave92-49852f51.png) |
| `org.ligi.passandroid` | 2026-12-09 | `b2520bd6` | dense 1602 colors (assets/org.ligi.passandroid-wave93-b2520bd6.png) |
| `com.github.mofosyne.tagdrop` | 2026-12-09 | `b2520bd6` | dense 875 colors (assets/com.github.mofosyne.tagdrop-wave93-b2520bd6.png) |
| `io.github.keco216.clockwork` | 2026-12-09 | `b2520bd6` | dense 826 colors (assets/io.github.keco216.clockwork-wave93-b2520bd6.png) |
| `org.c_base.c_beam` | 2026-12-09 | `1026ffe0` | dense 5599 colors (assets/org.c_base.c_beam-wave94-1026ffe0.png) |
| `com.example.timenotification` | 2026-12-09 | `1026ffe0` | dense 2019 colors (assets/com.example.timenotification-wave94-1026ffe0.png) |
| `ch.cryptobit.letterbox` | 2026-12-09 | `1026ffe0` | dense 1387 colors (assets/ch.cryptobit.letterbox-wave94-1026ffe0.png) |
| `com.blueapps.egyptianwriter` | 2026-12-09 | `aecabf15` | dense 950 colors (assets/com.blueapps.egyptianwriter-wave95-aecabf15.png) |
| `com.anysoftkeyboard.languagepack.russian2` | 2026-12-09 | `aecabf15` | dense 871 colors (assets/com.anysoftkeyboard.languagepack.russian2-wave95-aecabf15.png) |
| `io.github.digvijaylp.OpenTeleScopeVR` | 2026-12-09 | `aecabf15` | dense 631 colors (assets/io.github.digvijaylp.OpenTeleScopeVR-wave95-aecabf15.png) |
| `com.oF2pks.jquarks` | 2026-12-09 | `aecabf15` | REGRESSION SUSPECT: best 1538 -> 106 (assets/com.oF2pks.jquarks-wave95-aecabf15-regressed.png) |
| `com.dhangofa.networktoggle` | 2026-12-09 | `b2ef4afe` | dense 2837 colors (assets/com.dhangofa.networktoggle-wave96-b2ef4afe.png) |
| `de.hohnepeople.keepadb` | 2026-12-09 | `b2ef4afe` | dense 1689 colors (assets/de.hohnepeople.keepadb-wave96-b2ef4afe.png) |
| `com.tripperdee.salmontracker` | 2026-12-09 | `b2ef4afe` | dense 1436 colors (assets/com.tripperdee.salmontracker-wave96-b2ef4afe.png) |
| `free.rm.skytube.legacy.oss` | 2026-12-09 | `9ae86161` | dense 78840 colors (assets/free.rm.skytube.legacy.oss-wave97-9ae86161.png) |
| `com.github.trivialloop.scorehub` | 2026-12-09 | `9ae86161` | dense 17955 colors (assets/com.github.trivialloop.scorehub-wave97-9ae86161.png) |
| `cat.pantsu.nyaapantsu` | 2026-12-09 | `9ae86161` | dense 6374 colors (assets/cat.pantsu.nyaapantsu-wave97-9ae86161.png) |
| `io.github.domi04151309.home` | 2026-12-09 | `0c98d965` | dense 7163 colors (assets/io.github.domi04151309.home-wave98-0c98d965.png) |
| `cz.kyblsoft.meshcore.signaltester` | 2026-12-09 | `0c98d965` | dense 3046 colors (assets/cz.kyblsoft.meshcore.signaltester-wave98-0c98d965.png) |
| `net.moasdawiki.app` | 2026-12-09 | `0c98d965` | dense 1706 colors (assets/net.moasdawiki.app-wave98-0c98d965.png) |
| `ca.rmen.android.poetassistant` | 2026-12-09 | `0c98d965` | REGRESSION SUSPECT: best 904 -> 107 (assets/ca.rmen.android.poetassistant-wave98-0c98d965-regressed.png) |
| `com.cax.pmk.ext` | 2026-12-09 | `304a8b09` | dense 1392 colors (assets/com.cax.pmk.ext-wave99-304a8b09.png) |
| `ca.farrelltonsolar.classic` | 2026-12-09 | `304a8b09` | dense 882 colors (assets/ca.farrelltonsolar.classic-wave99-304a8b09.png) |
| `in.sunilpaulmathew.ashell` | 2026-12-09 | `304a8b09` | dense 745 colors (assets/in.sunilpaulmathew.ashell-wave99-304a8b09.png) |
| `com.smartfind.app` | 2026-12-09 | `ebfc3d1d` | dense 1083 colors (assets/com.smartfind.app-wave100-ebfc3d1d.png) |
| `io.github.yawnoc.strokeinput` | 2026-12-09 | `ebfc3d1d` | dense 1001 colors (assets/io.github.yawnoc.strokeinput-wave100-ebfc3d1d.png) |
| `eu.woshicado.circletoshare` | 2026-12-09 | `ebfc3d1d` | dense 901 colors (assets/eu.woshicado.circletoshare-wave100-ebfc3d1d.png) |
| `com.maze_squirrel` | 2026-12-09 | `33afc735` | dense 6824 colors (assets/com.maze_squirrel-wave101-33afc735.png) |
| `dev.alexjyong.babbypaint` | 2026-12-09 | `33afc735` | dense 1968 colors (assets/dev.alexjyong.babbypaint-wave101-33afc735.png) |
| `dev.steamy.bitcointicker` | 2026-12-09 | `33afc735` | dense 1559 colors (assets/dev.steamy.bitcointicker-wave101-33afc735.png) |
| `com.tasomaniac.openwith.floss` | 2026-12-09 | `33afc735` | REGRESSION SUSPECT: best 3792 -> 201 (assets/com.tasomaniac.openwith.floss-wave101-33afc735-regressed.png) |
| `com.StudyDesk.app` | 2026-12-09 | `67895a49` | dense 3360 colors (assets/com.StudyDesk.app-wave102-67895a49.png) |
| `io.github.rajnishkmehta.dhwanicontrol` | 2026-12-09 | `67895a49` | dense 1089 colors (assets/io.github.rajnishkmehta.dhwanicontrol-wave102-67895a49.png) |
| `com.example.wiprober` | 2026-12-09 | `67895a49` | dense 1055 colors (assets/com.example.wiprober-wave102-67895a49.png) |
| `com.uli.bokyfivavahana2` | 2026-12-09 | `7e761ee4` | dense 1359 colors (assets/com.uli.bokyfivavahana2-wave103-7e761ee4.png) |
| `app.mcevoy.syncrecordapp` | 2026-12-09 | `7e761ee4` | dense 1067 colors (assets/app.mcevoy.syncrecordapp-wave103-7e761ee4.png) |
| `de.schliweb.sambalite` | 2026-12-09 | `7e761ee4` | dense 885 colors (assets/de.schliweb.sambalite-wave103-7e761ee4.png) |
| `com.oasisfeng.island.fdroid` | 2026-12-09 | `ec25d44c` | dense 657 colors (assets/com.oasisfeng.island.fdroid-wave104-ec25d44c.png) |
| `fr.jnda.android.flashalert` | 2026-12-09 | `ec25d44c` | dense 588 colors (assets/fr.jnda.android.flashalert-wave104-ec25d44c.png) |
| `livio.rssreader` | 2026-12-09 | `ec25d44c` | dense 504 colors (assets/livio.rssreader-wave104-ec25d44c.png) |
| `com.gurkenwerfer.calyx` | 2026-12-09 | `c51f0042` | dense 2153 colors (assets/com.gurkenwerfer.calyx-wave105-c51f0042.png) |
| `com.commit451.gitlab` | 2026-12-09 | `c51f0042` | dense 1667 colors (assets/com.commit451.gitlab-wave105-c51f0042.png) |
| `org.akvo.rsr.up` | 2026-12-09 | `c51f0042` | dense 1558 colors (assets/org.akvo.rsr.up-wave105-c51f0042.png) |
| `org.exarhteam.iitc_mobile` | 2026-12-09 | `0d5d6cdd` | dense 4124 colors (assets/org.exarhteam.iitc_mobile-wave106-0d5d6cdd.png) |
| `com.smartpack.packagemanager` | 2026-12-09 | `0d5d6cdd` | dense 807 colors (assets/com.smartpack.packagemanager-wave106-0d5d6cdd.png) |
| `org.transdroid.full` | 2026-12-09 | `0d5d6cdd` | dense 715 colors (assets/org.transdroid.full-wave106-0d5d6cdd.png) |
| `com.debojit.wallapp` | 2026-12-09 | `101e4152` | dense 31211 colors (assets/com.debojit.wallapp-wave107-101e4152.png) |
| `org.sufficientlysecure.keychain` | 2026-12-09 | `101e4152` | dense 1330 colors (assets/org.sufficientlysecure.keychain-wave107-101e4152.png) |
| `com.anysoftkeyboard.languagepack.rusyn` | 2026-12-09 | `101e4152` | dense 1094 colors (assets/com.anysoftkeyboard.languagepack.rusyn-wave107-101e4152.png) |
| `org.secuso.privacyfriendlytapemeasure` | 2026-12-09 | `792854ab` | dense 6982 colors (assets/org.secuso.privacyfriendlytapemeasure-wave108-792854ab.png) |
| `ro.bucharest.transit` | 2026-12-09 | `792854ab` | dense 2156 colors (assets/ro.bucharest.transit-wave108-792854ab.png) |
| `com.anysoftkeyboard.languagepack.persian` | 2026-12-09 | `792854ab` | dense 1159 colors (assets/com.anysoftkeyboard.languagepack.persian-wave108-792854ab.png) |
| `de.HS_Aalen.don` | 2026-12-09 | `191e30d9` | dense 12263 colors (assets/de.HS_Aalen.don-wave109-191e30d9.png) |
| `com.fm619.paperphoneplus` | 2026-12-09 | `191e30d9` | dense 8591 colors (assets/com.fm619.paperphoneplus-wave109-191e30d9.png) |
| `com.bri1.soundbored2` | 2026-12-09 | `191e30d9` | dense 8273 colors (assets/com.bri1.soundbored2-wave109-191e30d9.png) |
| `com.example.booklistingapk` | 2026-12-09 | `c2cce931` | dense 56452 colors (assets/com.example.booklistingapk-wave110-c2cce931.png) |
| `com.hos_dvk.easyphone.full` | 2026-12-09 | `c2cce931` | dense 25395 colors (assets/com.hos_dvk.easyphone.full-wave110-c2cce931.png) |
| `com.anysoftkeyboard.languagepack.catalan` | 2026-12-09 | `c2cce931` | dense 5497 colors (assets/com.anysoftkeyboard.languagepack.catalan-wave110-c2cce931.png) |
| `nl.devluuk.sleepywifi` | 2026-12-09 | `68c58f6b` | dense 3161 colors (assets/nl.devluuk.sleepywifi-wave111-68c58f6b.png) |
| `io.github.double77x.radioscout` | 2026-12-09 | `68c58f6b` | dense 2964 colors (assets/io.github.double77x.radioscout-wave111-68c58f6b.png) |
| `com.numguesser.tonio_rpchp.numberguesser` | 2026-12-09 | `68c58f6b` | dense 1015 colors (assets/com.numguesser.tonio_rpchp.numberguesser-wave111-68c58f6b.png) |
| `aah.mozart.usagedirectplus` | 2026-12-09 | `68c58f6b` | REGRESSION SUSPECT: best 451 -> 148 (assets/aah.mozart.usagedirectplus-wave111-68c58f6b-regressed.png) |
| `de.c3nav.droid` | 2026-12-09 | `26a88be2` | dense 8999 colors (assets/de.c3nav.droid-wave112-26a88be2.png) |
| `me.danb.retherm` | 2026-12-09 | `26a88be2` | dense 902 colors (assets/me.danb.retherm-wave112-26a88be2.png) |
| `io.keepalive.lite.android` | 2026-12-09 | `26a88be2` | dense 852 colors (assets/io.keepalive.lite.android-wave112-26a88be2.png) |
| `io.github.nyxar77.pulse` | 2026-12-09 | `c551f942` | dense 1550 colors (assets/io.github.nyxar77.pulse-wave113-c551f942.png) |
| `anonvpn.anon_next.android` | 2026-12-09 | `c551f942` | dense 1365 colors (assets/anonvpn.anon_next.android-wave113-c551f942.png) |
| `com.dtsykunov.pause` | 2026-12-09 | `c551f942` | dense 1341 colors (assets/com.dtsykunov.pause-wave113-c551f942.png) |
| `io.github.choganhq.chogan` | 2026-12-09 | `cc7a755c` | dense 1502 colors (assets/io.github.choganhq.chogan-wave114-cc7a755c.png) |
| `de.varengold.activeTAN` | 2026-12-09 | `cc7a755c` | dense 1489 colors (assets/de.varengold.activeTAN-wave114-cc7a755c.png) |
| `v4lpt.vpt.c016.TPC` | 2026-12-09 | `cc7a755c` | dense 877 colors (assets/v4lpt.vpt.c016.TPC-wave114-cc7a755c.png) |
| `eu.quelltext.counting` | 2026-12-09 | `ec17273c` | dense 2485 colors (assets/eu.quelltext.counting-wave115-ec17273c.png) |
| `de.qso.again` | 2026-12-09 | `ec17273c` | dense 907 colors (assets/de.qso.again-wave115-ec17273c.png) |
| `com.kunzisoft.keyboard.switcher` | 2026-12-09 | `ec17273c` | dense 897 colors (assets/com.kunzisoft.keyboard.switcher-wave115-ec17273c.png) |
| `de.nellessen.usercontrolleddecryptionoperations` | 2026-12-09 | `9fe3a1d6` | dense 6781 colors (assets/de.nellessen.usercontrolleddecryptionoperations-wave116-9fe3a1d6.png) |
| `com.redblaster.hsl.main` | 2026-12-09 | `9fe3a1d6` | dense 1256 colors (assets/com.redblaster.hsl.main-wave116-9fe3a1d6.png) |
| `com.github.siggel.coordinatejoker` | 2026-12-09 | `9fe3a1d6` | dense 972 colors (assets/com.github.siggel.coordinatejoker-wave116-9fe3a1d6.png) |
| `xyz.stignarnia.shelfly` | 2026-12-09 | `9fe3a1d6` | REGRESSION SUSPECT: best 478 -> 107 (assets/xyz.stignarnia.shelfly-wave116-9fe3a1d6-regressed.png) |
| `com.julij.arsovreme` | 2026-12-09 | `65c06c81` | dense 2338 colors (assets/com.julij.arsovreme-wave117-65c06c81.png) |
| `com.remotephone` | 2026-12-09 | `65c06c81` | dense 1255 colors (assets/com.remotephone-wave117-65c06c81.png) |
| `com.kolloware.wechange` | 2026-12-09 | `65c06c81` | dense 732 colors (assets/com.kolloware.wechange-wave117-65c06c81.png) |
| `ch.joshuah.bibleverseapp` | 2026-12-09 | `65c06c81` | REGRESSION SUSPECT: best 786 -> 239 (assets/ch.joshuah.bibleverseapp-wave117-65c06c81-regressed.png) |
| `fr.ign.geoportail` | 2026-12-09 | `dc50fb87` | dense 14180 colors (assets/fr.ign.geoportail-wave119-dc50fb87.png) |
| `com.bookstash.app` | 2026-12-09 | `dc50fb87` | dense 1508 colors (assets/com.bookstash.app-wave119-dc50fb87.png) |
| `org.herrlado.ask.languagepack.slovak` | 2026-12-09 | `dc50fb87` | dense 1159 colors (assets/org.herrlado.ask.languagepack.slovak-wave119-dc50fb87.png) |
| `codes.swistak.batterymonitor` | 2026-12-09 | `63aede6a` | dense 1511 colors (assets/codes.swistak.batterymonitor-wave120-63aede6a.png) |
| `com.yeapguy.volumescroll` | 2026-12-09 | `63aede6a` | dense 1326 colors (assets/com.yeapguy.volumescroll-wave120-63aede6a.png) |
| `org.woheller69.gpscockpit` | 2026-12-09 | `63aede6a` | dense 715 colors (assets/org.woheller69.gpscockpit-wave120-63aede6a.png) |
| `org.ligi.materialteatimer` | 2026-12-09 | `e67e54e9` | dense 21832 colors (assets/org.ligi.materialteatimer-wave121-e67e54e9.png) |
| `ar.kevinroberts.nicotind` | 2026-12-09 | `e67e54e9` | dense 17633 colors (assets/ar.kevinroberts.nicotind-wave121-e67e54e9.png) |
| `v4lpt.vpt.f003.gdp` | 2026-12-09 | `e67e54e9` | dense 929 colors (assets/v4lpt.vpt.f003.gdp-wave121-e67e54e9.png) |
| `com.aerotoad.thud` | 2026-12-09 | `e45c8f21` | dense 36857 colors (assets/com.aerotoad.thud-wave122-e45c8f21.png) |
| `org.asafonov.blockbuster` | 2026-12-09 | `e45c8f21` | dense 2887 colors (assets/org.asafonov.blockbuster-wave122-e45c8f21.png) |
| `com.hifnawy.caffeinate` | 2026-12-09 | `e45c8f21` | dense 1040 colors (assets/com.hifnawy.caffeinate-wave122-e45c8f21.png) |
| `net.osmtracker` | 2026-12-09 | `83f96ba6` | dense 4336 colors (assets/net.osmtracker-wave123-83f96ba6.png) |
| `net.gsantner.markor` | 2026-12-09 | `83f96ba6` | dense 1734 colors (assets/net.gsantner.markor-wave123-83f96ba6.png) |
| `org.disroot.disrootapp` | 2026-12-09 | `83f96ba6` | dense 1182 colors (assets/org.disroot.disrootapp-wave123-83f96ba6.png) |
| `org.asafonov.accelerace` | 2026-12-09 | `f29379a1` | dense 11606 colors (assets/org.asafonov.accelerace-wave124-f29379a1.png) |
| `net.ktnx.mobileledger` | 2026-12-09 | `f29379a1` | dense 534 colors (assets/net.ktnx.mobileledger-wave124-f29379a1.png) |
| `de.kaffeemitkoffein.imagepipe` | 2026-12-09 | `f29379a1` | dense 452 colors (assets/de.kaffeemitkoffein.imagepipe-wave124-f29379a1.png) |
| `app.fedilab.mobilizon` | 2026-12-09 | `f29379a1` | REGRESSION SUSPECT: best 6693 -> 233 (assets/app.fedilab.mobilizon-wave124-f29379a1-regressed.png) |
| `com.meteocool` | 2026-12-10 | `f29379a1` | dense 904 colors (assets/com.meteocool-wave125-f29379a1.png) |
| `com.miroir` | 2026-12-10 | `f29379a1` | dense 895 colors (assets/com.miroir-wave125-f29379a1.png) |
| `v4lpt.vpt.f005.rsd` | 2026-12-10 | `f29379a1` | dense 882 colors (assets/v4lpt.vpt.f005.rsd-wave125-f29379a1.png) |
| `org.stendhalgame.client` | 2026-12-10 | `a2a399c1` | dense 53010 colors (assets/org.stendhalgame.client-wave126-a2a399c1.png) |
| `ar.kevinroberts.nicotind.tv` | 2026-12-10 | `a2a399c1` | dense 17872 colors (assets/ar.kevinroberts.nicotind.tv-wave126-a2a399c1.png) |
| `org.schabi.newpipe.localserver` | 2026-12-10 | `a2a399c1` | dense 1587 colors (assets/org.schabi.newpipe.localserver-wave126-a2a399c1.png) |
| `com.anysoftkeyboard.theme.israel64` | 2026-12-10 | `26e78124` | dense 10436 colors (assets/com.anysoftkeyboard.theme.israel64-wave127-26e78124.png) |
| `io.coinos.fdroid` | 2026-12-10 | `26e78124` | dense 2445 colors (assets/io.coinos.fdroid-wave127-26e78124.png) |
| `dev.atajan.lingva_android` | 2026-12-10 | `26e78124` | dense 1457 colors (assets/dev.atajan.lingva_android-wave127-26e78124.png) |
| `de.reimardoeffinger.quickdic` | 2026-12-10 | `d8a24e67` | dense 2686 colors (assets/de.reimardoeffinger.quickdic-wave128-d8a24e67.png) |
| `com.vulnerabbity.geoperion` | 2026-12-10 | `d8a24e67` | dense 1162 colors (assets/com.vulnerabbity.geoperion-wave128-d8a24e67.png) |
| `com.anysoftkeyboard.languagepack.osspolish` | 2026-12-10 | `d8a24e67` | dense 1159 colors (assets/com.anysoftkeyboard.languagepack.osspolish-wave128-d8a24e67.png) |
| `com.easyfitness` | 2026-12-10 | `ce90e00d` | dense 9614 colors (assets/com.easyfitness-wave132-ce90e00d.png) |
| `au.com.wallaceit.reddinator` | 2026-12-10 | `ce90e00d` | dense 7026 colors (assets/au.com.wallaceit.reddinator-wave132-ce90e00d.png) |
| `v4lpt.vpt.i018.vpc` | 2026-12-10 | `ce90e00d` | dense 1336 colors (assets/v4lpt.vpt.i018.vpc-wave132-ce90e00d.png) |
| `io.github.rinoprogram.audiovisualizer` | 2026-12-10 | `6bd9f964` | dense 4310 colors (assets/io.github.rinoprogram.audiovisualizer-wave134-6bd9f964.png) |
| `com.kasette.app` | 2026-12-10 | `6bd9f964` | dense 2169 colors (assets/com.kasette.app-wave134-6bd9f964.png) |
| `wtf.chihuahua.huallet` | 2026-12-10 | `6bd9f964` | dense 1647 colors (assets/wtf.chihuahua.huallet-wave134-6bd9f964.png) |
| `be.knars.netflixtoimdb` | 2026-12-10 | `306b71f8` | dense 22060 colors (assets/be.knars.netflixtoimdb-wave135-306b71f8.png) |
| `com.debojitsantra.backlogtracker` | 2026-12-10 | `306b71f8` | dense 4099 colors (assets/com.debojitsantra.backlogtracker-wave135-306b71f8.png) |
| `com.reteget` | 2026-12-10 | `306b71f8` | dense 1149 colors (assets/com.reteget-wave135-306b71f8.png) |
| `com.jellodog.chat` | 2026-12-10 | `ebf076f9` | dense 1195 colors (assets/com.jellodog.chat-wave136-ebf076f9.png) |
| `org.sosalerter.app` | 2026-12-10 | `ebf076f9` | dense 1191 colors (assets/org.sosalerter.app-wave136-ebf076f9.png) |
| `com.autismprime.fall` | 2026-12-10 | `ebf076f9` | dense 1087 colors (assets/com.autismprime.fall-wave136-ebf076f9.png) |
| `com.atr.hiit` | 2026-12-10 | `ebf076f9` | REGRESSION SUSPECT: best 534 -> 126 (assets/com.atr.hiit-wave136-ebf076f9-regressed.png) |
| `com.jmstudios.chibe` | 2026-12-10 | `ebf076f9` | REGRESSION SUSPECT: best 2211 -> 292 (assets/com.jmstudios.chibe-wave136-ebf076f9-regressed.png) |
| `uk.megalith.lidar` | 2026-12-10 | `bfe83f5b` | dense 9702 colors (assets/uk.megalith.lidar-wave137-bfe83f5b.png) |
| `org.anothermonitor` | 2026-12-10 | `bfe83f5b` | dense 1483 colors (assets/org.anothermonitor-wave137-bfe83f5b.png) |
| `org.noise_planet.noisecapture` | 2026-12-10 | `bfe83f5b` | dense 1128 colors (assets/org.noise_planet.noisecapture-wave137-bfe83f5b.png) |
| `org.malinux.lectureFrancais.actLecture` | 2026-12-10 | `7f021a34` | dense 4888 colors (assets/org.malinux.lectureFrancais.actLecture-wave138-7f021a34.png) |
| `io.gitlab.listentogether` | 2026-12-10 | `7f021a34` | dense 1466 colors (assets/io.gitlab.listentogether-wave138-7f021a34.png) |
| `com.streamplayer.app` | 2026-12-10 | `7f021a34` | dense 1100 colors (assets/com.streamplayer.app-wave138-7f021a34.png) |
| `org.itishka.pointim` | 2026-12-10 | `3c296ead` | dense 14445 colors (assets/org.itishka.pointim-wave139-3c296ead.png) |
| `fr.mobdev.peertubelive` | 2026-12-10 | `3c296ead` | dense 2558 colors (assets/fr.mobdev.peertubelive-wave139-3c296ead.png) |
| `com.prayertimemuter` | 2026-12-10 | `3c296ead` | dense 907 colors (assets/com.prayertimemuter-wave139-3c296ead.png) |
| `v4lpt.vpt.f023.MYC` | 2026-12-10 | `8704ec19` | dense 1143 colors (assets/v4lpt.vpt.f023.MYC-wave140-8704ec19.png) |
| `com.keithvassallo.ncmediaprovider` | 2026-12-10 | `8704ec19` | dense 870 colors (assets/com.keithvassallo.ncmediaprovider-wave140-8704ec19.png) |
| `site.aroy.phosphor` | 2026-12-10 | `8704ec19` | dense 811 colors (assets/site.aroy.phosphor-wave140-8704ec19.png) |
| `com.anysoftkeyboard.theme.ics` | 2026-12-10 | `a9452d61` | dense 1261 colors (assets/com.anysoftkeyboard.theme.ics-wave141-a9452d61.png) |
| `com.daemon.ssh` | 2026-12-10 | `a9452d61` | dense 1009 colors (assets/com.daemon.ssh-wave141-a9452d61.png) |
| `org.og8.a1tox` | 2026-12-10 | `a9452d61` | dense 948 colors (assets/org.og8.a1tox-wave141-a9452d61.png) |
| `com.rabbitcompany.passky` | 2026-12-10 | `01283189` | dense 1461 colors (assets/com.rabbitcompany.passky-wave142-01283189.png) |
| `au.id.colby.nfcquicksettings` | 2026-12-10 | `01283189` | dense 633 colors (assets/au.id.colby.nfcquicksettings-wave142-01283189.png) |
| `org.sw24softwares.starkeverben` | 2026-12-10 | `01283189` | dense 537 colors (assets/org.sw24softwares.starkeverben-wave142-01283189.png) |
| `xyz.blorpblorp.app` | 2026-12-10 | `a03a0cae` | dense 34449 colors (assets/xyz.blorpblorp.app-wave143-a03a0cae.png) |
| `com.omelan.cofi` | 2026-12-10 | `a03a0cae` | dense 882 colors (assets/com.omelan.cofi-wave143-a03a0cae.png) |
| `de.hampager.dapnetmobile` | 2026-12-10 | `a03a0cae` | dense 773 colors (assets/de.hampager.dapnetmobile-wave143-a03a0cae.png) |
| `truewatcher.tower` | 2026-12-10 | `a4caad93` | dense 2126 colors (assets/truewatcher.tower-wave144-a4caad93.png) |
| `de.pritcloud.appstow` | 2026-12-10 | `a4caad93` | dense 1546 colors (assets/de.pritcloud.appstow-wave144-a4caad93.png) |
| `org.scid.android` | 2026-12-10 | `a4caad93` | dense 1120 colors (assets/org.scid.android-wave144-a4caad93.png) |
| `io.github.digitalvalut.logos` | 2026-12-10 | `0595e25b` | dense 11731 colors (assets/io.github.digitalvalut.logos-wave145-0595e25b.png) |
| `io.jozo.prayerbook` | 2026-12-10 | `0595e25b` | dense 1868 colors (assets/io.jozo.prayerbook-wave145-0595e25b.png) |
| `ca.vaults.randomlydie` | 2026-12-10 | `0595e25b` | dense 1511 colors (assets/ca.vaults.randomlydie-wave145-0595e25b.png) |
| `com.password.monitor` | 2026-12-10 | `0595e25b` | REGRESSION SUSPECT: best 383 -> 131 (assets/com.password.monitor-wave145-0595e25b-regressed.png) |
| `io.github.cinocinorob.gruzzolo` | 2026-12-10 | `7d982423` | dense 17684 colors (assets/io.github.cinocinorob.gruzzolo-wave146-7d982423.png) |
| `au.com.wallaceit.reddinator` | 2026-12-10 | `7d982423` | dense 7026 colors (assets/au.com.wallaceit.reddinator-wave146-7d982423.png) |
| `com.julij.arsovreme` | 2026-12-10 | `7d982423` | dense 2142 colors (assets/com.julij.arsovreme-wave146-7d982423.png) |
| `de.monocles.chat` | 2026-12-10 | `7d982423` | REGRESSION SUSPECT: best 347 -> 132 (assets/de.monocles.chat-wave146-7d982423-regressed.png) |
| `fr.ign.geoportail` | 2026-12-10 | `814a3060` | dense 14469 colors (assets/fr.ign.geoportail-wave147-814a3060.png) |
| `com.destructo.botox` | 2026-12-10 | `814a3060` | dense 1641 colors (assets/com.destructo.botox-wave147-814a3060.png) |
| `com.agatamessina.quandointv` | 2026-12-10 | `814a3060` | dense 756 colors (assets/com.agatamessina.quandointv-wave147-814a3060.png) |
| `com.voyagerfiles` | 2026-12-10 | `f10963d9` | dense 1472 colors (assets/com.voyagerfiles-wave148-f10963d9.png) |
| `com.cax.pmk.ext` | 2026-12-10 | `f10963d9` | dense 1430 colors (assets/com.cax.pmk.ext-wave148-f10963d9.png) |
| `eu.veldsoft.complica4` | 2026-12-10 | `f10963d9` | dense 1177 colors (assets/eu.veldsoft.complica4-wave148-f10963d9.png) |
| `net.xtlive.EDL.Dashboard` | 2026-12-10 | `f10963d9` | REGRESSION SUSPECT: best 1459 -> 273 (assets/net.xtlive.EDL.Dashboard-wave148-f10963d9-regressed.png) |
| `net.gitsaibot.af` | 2026-12-10 | `8ecfd06c` | dense 6139 colors (assets/net.gitsaibot.af-wave149-8ecfd06c.png) |
| `io.github.rinoprogram.audiovisualizer` | 2026-12-10 | `8ecfd06c` | dense 4422 colors (assets/io.github.rinoprogram.audiovisualizer-wave149-8ecfd06c.png) |
| `ro.bucharest.transit` | 2026-12-10 | `8ecfd06c` | dense 2210 colors (assets/ro.bucharest.transit-wave149-8ecfd06c.png) |
| `com.trikset.gamepad2` | 2026-12-10 | `8ecfd06c` | REGRESSION SUSPECT: best 1081 -> 429 (assets/com.trikset.gamepad2-wave149-8ecfd06c-regressed.png) |
| `de.kaffeemitkoffein.feinstaubwidget` | 2026-12-10 | `d86be8fc` | dense 21082 colors (assets/de.kaffeemitkoffein.feinstaubwidget-wave150-d86be8fc.png) |
| `eu.veldsoft.fish.rings` | 2026-12-10 | `d86be8fc` | dense 5899 colors (assets/eu.veldsoft.fish.rings-wave150-d86be8fc.png) |
| `com.github.mkalmousli.floating_mute` | 2026-12-10 | `d86be8fc` | dense 1318 colors (assets/com.github.mkalmousli.floating_mute-wave150-d86be8fc.png) |
| `de.nellessen.usercontrolleddecryptionoperations` | 2026-12-10 | `90a64eac` | dense 6885 colors (assets/de.nellessen.usercontrolleddecryptionoperations-wave151-90a64eac.png) |
| `org.transdroid.full` | 2026-12-10 | `90a64eac` | dense 813 colors (assets/org.transdroid.full-wave151-90a64eac.png) |
| `io.github.buildsbyben.shoppinglistcalc` | 2026-12-10 | `90a64eac` | dense 754 colors (assets/io.github.buildsbyben.shoppinglistcalc-wave151-90a64eac.png) |
| `com.aradar.vibecheck` | 2026-12-10 | `f58f4445` | dense 1825 colors (assets/com.aradar.vibecheck-wave152-f58f4445.png) |
| `com.geauxweather.app` | 2026-12-10 | `f58f4445` | dense 1778 colors (assets/com.geauxweather.app-wave152-f58f4445.png) |
| `com.autismprime.fall` | 2026-12-10 | `f58f4445` | dense 1186 colors (assets/com.autismprime.fall-wave152-f58f4445.png) |
| `org.asafonov.accelerace` | 2026-12-10 | `7caeada5` | dense 11721 colors (assets/org.asafonov.accelerace-wave153-7caeada5.png) |
| `io.github.codeg0blin.videowallpaper` | 2026-12-10 | `7caeada5` | dense 1051 colors (assets/io.github.codeg0blin.videowallpaper-wave153-7caeada5.png) |
| `org.androidlabs.termuxvault` | 2026-12-10 | `7caeada5` | dense 920 colors (assets/org.androidlabs.termuxvault-wave153-7caeada5.png) |
| `org.anothermonitor` | 2026-12-10 | `33e89fb8` | dense 1544 colors (assets/org.anothermonitor-wave154-33e89fb8.png) |
| `de.fff.ccgt` | 2026-12-10 | `33e89fb8` | dense 980 colors (assets/de.fff.ccgt-wave154-33e89fb8.png) |
| `com.joeld.minesweeper` | 2026-12-10 | `33e89fb8` | dense 980 colors (assets/com.joeld.minesweeper-wave154-33e89fb8.png) |
| `com.github.niccokunzmann.hanumanchalisa` | 2026-12-10 | `88a21356` | dense 187009 colors (assets/com.github.niccokunzmann.hanumanchalisa-wave155-88a21356.png) |
| `uk.megalith.lidar` | 2026-12-10 | `88a21356` | dense 9792 colors (assets/uk.megalith.lidar-wave155-88a21356.png) |
| `net.moasdawiki.app` | 2026-12-10 | `88a21356` | dense 1746 colors (assets/net.moasdawiki.app-wave155-88a21356.png) |
| `net.gsantner.markor` | 2026-12-10 | `59e88803` | dense 1774 colors (assets/net.gsantner.markor-wave156-59e88803.png) |
| `v4lpt.vpt.pwg` | 2026-12-10 | `59e88803` | dense 1071 colors (assets/v4lpt.vpt.pwg-wave156-59e88803.png) |
| `com.git.amarradi.leafpad` | 2026-12-10 | `59e88803` | dense 853 colors (assets/com.git.amarradi.leafpad-wave156-59e88803.png) |
| `dk.dustytales.sixshooter` | 2026-12-10 | `5ae27417` | dense 18560 colors (assets/dk.dustytales.sixshooter-wave157-5ae27417.png) |
| `com.fm619.paperphoneplus` | 2026-12-10 | `5ae27417` | dense 8642 colors (assets/com.fm619.paperphoneplus-wave157-5ae27417.png) |
| `at.h4x.awhip` | 2026-12-10 | `5ae27417` | dense 3346 colors (assets/at.h4x.awhip-wave157-5ae27417.png) |
| `org.wikipedia` | 2026-12-10 | `7069811c` | dense 38240 colors (assets/org.wikipedia-wave158-7069811c.png) |
| `io.gitlab.listentogether` | 2026-12-10 | `7069811c` | dense 1572 colors (assets/io.gitlab.listentogether-wave158-7069811c.png) |
| `com.oF2pks.jquarks` | 2026-12-10 | `7069811c` | dense 1538 colors (assets/com.oF2pks.jquarks-wave158-7069811c.png) |
| `xyz.cmcdaniel.localcrop` | 2026-12-10 | `cdf9c08f` | dense 1477 colors (assets/xyz.cmcdaniel.localcrop-wave159-cdf9c08f.png) |
| `com.yeapguy.volumescroll` | 2026-12-10 | `cdf9c08f` | dense 1435 colors (assets/com.yeapguy.volumescroll-wave159-cdf9c08f.png) |
| `com.dede.android_eggs` | 2026-12-10 | `cdf9c08f` | dense 1094 colors (assets/com.dede.android_eggs-wave159-cdf9c08f.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-10 | `6238cb36` | dense 42955 colors (assets/io.github.jens_3.socialdeductiongame-wave160-6238cb36.png) |
| `com.easyfitness` | 2026-12-10 | `6238cb36` | dense 9713 colors (assets/com.easyfitness-wave160-6238cb36.png) |
| `com.halftab.breakthrough` | 2026-12-10 | `6238cb36` | dense 2276 colors (assets/com.halftab.breakthrough-wave160-6238cb36.png) |
| `x653.bullseye` | 2026-12-10 | `50b95bf1` | dense 9568 colors (assets/x653.bullseye-wave161-50b95bf1.png) |
| `org.secuso.privacyfriendlyboardgameclock` | 2026-12-10 | `50b95bf1` | dense 781 colors (assets/org.secuso.privacyfriendlyboardgameclock-wave161-50b95bf1.png) |
| `tech.techlore.plexus` | 2026-12-10 | `50b95bf1` | dense 498 colors (assets/tech.techlore.plexus-wave161-50b95bf1.png) |
| `com.easwareapps.transparentwidget` | 2026-12-10 | `2728768c` | dense 1356 colors (assets/com.easwareapps.transparentwidget-wave162-2728768c.png) |
| `de.live.gdev.timetracker` | 2026-12-10 | `2728768c` | dense 1352 colors (assets/de.live.gdev.timetracker-wave162-2728768c.png) |
| `org.woheller69.arity` | 2026-12-10 | `2728768c` | dense 1205 colors (assets/org.woheller69.arity-wave162-2728768c.png) |
| `io.github.gsantner.memetastic` | 2026-12-10 | `9b30de58` | dense 12533 colors (assets/io.github.gsantner.memetastic-wave163-9b30de58.png) |
| `com.anysoftkeyboard.theme.israel64` | 2026-12-10 | `9b30de58` | dense 10690 colors (assets/com.anysoftkeyboard.theme.israel64-wave163-9b30de58.png) |
| `app.cliphistory` | 2026-12-10 | `9b30de58` | dense 1225 colors (assets/app.cliphistory-wave163-9b30de58.png) |
| `cat.pantsu.nyaapantsu` | 2026-12-10 | `14386d92` | dense 6451 colors (assets/cat.pantsu.nyaapantsu-wave164-14386d92.png) |
| `net.opendsp.x4x4` | 2026-12-10 | `14386d92` | dense 1061 colors (assets/net.opendsp.x4x4-wave164-14386d92.png) |
| `de.hampager.dapnetmobile` | 2026-12-10 | `14386d92` | dense 978 colors (assets/de.hampager.dapnetmobile-wave164-14386d92.png) |
| `net.opendsp.x4x4` | 2026-12-10 | `14386d92` | REGRESSION SUSPECT: best 3466 -> 1061 (assets/net.opendsp.x4x4-wave164-14386d92-regressed.png) |
| `org.secuso.privacyfriendlytapemeasure` | 2026-12-10 | `47687e1d` | dense 7080 colors (assets/org.secuso.privacyfriendlytapemeasure-wave165-47687e1d.png) |
| `com.swatian.oceannex.free` | 2026-12-10 | `47687e1d` | dense 1711 colors (assets/com.swatian.oceannex.free-wave165-47687e1d.png) |
| `app.chompass` | 2026-12-10 | `47687e1d` | dense 1081 colors (assets/app.chompass-wave165-47687e1d.png) |
| `com.anysoftkeyboard.theme.three_d` | 2026-12-10 | `bd74d466` | dense 2080 colors (assets/com.anysoftkeyboard.theme.three_d-wave166-bd74d466.png) |
| `v4lpt.vpt.i018.vpc` | 2026-12-10 | `bd74d466` | dense 1383 colors (assets/v4lpt.vpt.i018.vpc-wave166-bd74d466.png) |
| `ie.delilahsthings.soothingloop` | 2026-12-10 | `bd74d466` | dense 973 colors (assets/ie.delilahsthings.soothingloop-wave166-bd74d466.png) |
| `com.anysoftkeyboard.languagepack.arabic` | 2026-12-10 | `bfee369f` | dense 4992 colors (assets/com.anysoftkeyboard.languagepack.arabic-wave167-bfee369f.png) |
| `com.anysoftkeyboard.languagepack.indonesian` | 2026-12-10 | `bfee369f` | dense 3767 colors (assets/com.anysoftkeyboard.languagepack.indonesian-wave167-bfee369f.png) |
| `art.tessell.editor` | 2026-12-10 | `bfee369f` | dense 1605 colors (assets/art.tessell.editor-wave167-bfee369f.png) |
| `eu.roggstar.luigithehunter.dsaassistent` | 2026-12-10 | `fc156c6d` | dense 840 colors (assets/eu.roggstar.luigithehunter.dsaassistent-wave168-fc156c6d.png) |
| `net.sourceforge.dibdib.android.dib2qm` | 2026-12-10 | `fc156c6d` | dense 691 colors (assets/net.sourceforge.dibdib.android.dib2qm-wave168-fc156c6d.png) |
| `org.secuso.privacyfriendlysketching` | 2026-12-10 | `fc156c6d` | dense 643 colors (assets/org.secuso.privacyfriendlysketching-wave168-fc156c6d.png) |
| `org.xbmc.kore` | 2026-12-10 | `51a808d4` | dense 2591 colors (assets/org.xbmc.kore-wave169-51a808d4.png) |
| `com.k2040.escaagnellis` | 2026-12-10 | `51a808d4` | dense 1801 colors (assets/com.k2040.escaagnellis-wave169-51a808d4.png) |
| `dev.atajan.lingva_android` | 2026-12-10 | `51a808d4` | dense 1564 colors (assets/dev.atajan.lingva_android-wave169-51a808d4.png) |
| `de.reimardoeffinger.quickdic` | 2026-12-10 | `a46e2047` | dense 2756 colors (assets/de.reimardoeffinger.quickdic-wave170-a46e2047.png) |
| `com.wattwurm.toodoo` | 2026-12-10 | `a46e2047` | dense 1076 colors (assets/com.wattwurm.toodoo-wave170-a46e2047.png) |
| `com.fmsys.snapdrop` | 2026-12-10 | `a46e2047` | dense 683 colors (assets/com.fmsys.snapdrop-wave170-a46e2047.png) |
| `app.agneldev.kochitransitgo` | 2026-12-10 | `a46e2047` | REGRESSION SUSPECT: best 2297 -> 666 (assets/app.agneldev.kochitransitgo-wave170-a46e2047-regressed.png) |
| `app.fedilab.mobilizon` | 2026-12-10 | `a671f7bc` | REGRESSION SUSPECT: best 6693 -> 330 (assets/app.fedilab.mobilizon-wave171-a671f7bc-regressed.png) |
| `io.github.domi04151309.home` | 2026-12-10 | `00383c02` | dense 7334 colors (assets/io.github.domi04151309.home-wave172-00383c02.png) |
| `eu.quelltext.counting` | 2026-12-10 | `00383c02` | dense 2525 colors (assets/eu.quelltext.counting-wave172-00383c02.png) |
| `com.zoffcc.applications.aod` | 2026-12-10 | `00383c02` | dense 763 colors (assets/com.zoffcc.applications.aod-wave172-00383c02.png) |
| `com.binaryunit.aodled` | 2026-12-10 | `d5ba5c261` | dense 1681 colors (assets/com.binaryunit.aodled-wave173-d5ba5c261.png) |
| `com.akexorcist.ruammij` | 2026-12-10 | `d5ba5c261` | dense 998 colors (assets/com.akexorcist.ruammij-wave173-d5ba5c261.png) |
| `de.mw136.tonuino` | 2026-12-10 | `d5ba5c261` | dense 640 colors (assets/de.mw136.tonuino-wave173-d5ba5c261.png) |
| `com.noirgym.app` | 2026-12-10 | `07d2579f5` | dense 18776 colors (assets/com.noirgym.app-wave174-07d2579f5.png) |
| `fr.mobdev.peertubelive` | 2026-12-10 | `07d2579f5` | dense 2920 colors (assets/fr.mobdev.peertubelive-wave174-07d2579f5.png) |
| `com.jakubhlavacek.gtfsrealtimemap` | 2026-12-10 | `07d2579f5` | dense 1816 colors (assets/com.jakubhlavacek.gtfsrealtimemap-wave174-07d2579f5.png) |
| `com.supershopaholic` | 2026-12-10 | `d7a580277` | dense 4739 colors (assets/com.supershopaholic-wave175-d7a580277.png) |
| `com.dhangofa.networktoggle` | 2026-12-10 | `d7a580277` | dense 3120 colors (assets/com.dhangofa.networktoggle-wave175-d7a580277.png) |
| `ca.vaults.randomlydie` | 2026-12-10 | `d7a580277` | dense 1614 colors (assets/ca.vaults.randomlydie-wave175-d7a580277.png) |
| `eu.veldsoft.colors.overflow` | 2026-12-10 | `d7a580277` | REGRESSION SUSPECT: best 1277 -> 293 (assets/eu.veldsoft.colors.overflow-wave175-d7a580277-regressed.png) |
| `com.tasomaniac.openwith.floss` | 2026-12-10 | `d7a580277` | REGRESSION SUSPECT: best 3792 -> 280 (assets/com.tasomaniac.openwith.floss-wave175-d7a580277-regressed.png) |
| `io.github.lunchwine.spacetraderclassic` | 2026-12-10 | `37e70876b` | dense 45989 colors (assets/io.github.lunchwine.spacetraderclassic-wave176-37e70876b.png) |
| `org.herrlado.ask.languagepack.czech` | 2026-12-10 | `37e70876b` | dense 4968 colors (assets/org.herrlado.ask.languagepack.czech-wave176-37e70876b.png) |
| `com.alaskalinuxuser.rilcontrol` | 2026-12-10 | `37e70876b` | dense 1839 colors (assets/com.alaskalinuxuser.rilcontrol-wave176-37e70876b.png) |
| `com.jmstudios.chibe` | 2026-12-10 | `37e70876b` | REGRESSION SUSPECT: best 2211 -> 332 (assets/com.jmstudios.chibe-wave176-37e70876b-regressed.png) |
| `com.tengu.sharetoclipboard` | 2026-12-10 | `6c38237d8` | dense 1818 colors (assets/com.tengu.sharetoclipboard-wave177-6c38237d8.png) |
| `org.billthefarmer.buses` | 2026-12-10 | `6c38237d8` | dense 1494 colors (assets/org.billthefarmer.buses-wave177-6c38237d8.png) |
| `one.scarecrow.games.OPMT` | 2026-12-10 | `6c38237d8` | dense 1014 colors (assets/one.scarecrow.games.OPMT-wave177-6c38237d8.png) |
| `com.bri1.soundbored2` | 2026-12-10 | `2e806b674` | dense 8279 colors (assets/com.bri1.soundbored2-wave178-2e806b674.png) |
| `org.malinux.lectureFrancais.actLecture` | 2026-12-10 | `2e806b674` | dense 4928 colors (assets/org.malinux.lectureFrancais.actLecture-wave178-2e806b674.png) |
| `org.scoutant.blokish` | 2026-12-10 | `2e806b674` | dense 2298 colors (assets/org.scoutant.blokish-wave178-2e806b674.png) |
| `org.freemaps.datum` | 2026-12-10 | `c5776a234` | dense 24435 colors (assets/org.freemaps.datum-wave179-c5776a234.png) |
| `com.cityzen.cityzen` | 2026-12-10 | `c5776a234` | dense 3405 colors (assets/com.cityzen.cityzen-wave179-c5776a234.png) |
| `pc.javier.seguime` | 2026-12-10 | `c5776a234` | dense 2982 colors (assets/pc.javier.seguime-wave179-c5776a234.png) |
| `eu.veldsoft.house.of.cards` | 2026-12-10 | `f454cc3d1` | dense 5926 colors (assets/eu.veldsoft.house.of.cards-wave180-f454cc3d1.png) |
| `de.chadenas.cpudefense` | 2026-12-10 | `f454cc3d1` | dense 3601 colors (assets/de.chadenas.cpudefense-wave180-f454cc3d1.png) |
| `org.noise_planet.noisecapture` | 2026-12-10 | `f454cc3d1` | dense 1175 colors (assets/org.noise_planet.noisecapture-wave180-f454cc3d1.png) |
| `com.bombfork.opensecretsanta` | 2026-12-10 | `7986537b4` | dense 2439 colors (assets/com.bombfork.opensecretsanta-wave181-7986537b4.png) |
| `com.manimarank.websitemonitor` | 2026-12-10 | `7986537b4` | dense 1302 colors (assets/com.manimarank.websitemonitor-wave181-7986537b4.png) |
| `phone.vishnu.quotes` | 2026-12-10 | `7986537b4` | dense 1275 colors (assets/phone.vishnu.quotes-wave181-7986537b4.png) |
| `com.wagebit.app` | 2026-12-10 | `293a08b94` | dense 1219 colors (assets/com.wagebit.app-wave182-293a08b94.png) |
| `de.markusfisch.android.screentime` | 2026-12-10 | `293a08b94` | dense 673 colors (assets/de.markusfisch.android.screentime-wave182-293a08b94.png) |
| `com.rechnen.app` | 2026-12-10 | `293a08b94` | dense 635 colors (assets/com.rechnen.app-wave182-293a08b94.png) |
| `org.billthefarmer.accordion` | 2026-12-10 | `c9f8bcd3c` | dense 18499 colors (assets/org.billthefarmer.accordion-wave183-c9f8bcd3c.png) |
| `codes.swistak.batterymonitor` | 2026-12-10 | `c9f8bcd3c` | dense 1618 colors (assets/codes.swistak.batterymonitor-wave183-c9f8bcd3c.png) |
| `dev.margani.ghest` | 2026-12-10 | `c9f8bcd3c` | dense 880 colors (assets/dev.margani.ghest-wave183-c9f8bcd3c.png) |
| `de.c3nav.droid` | 2026-12-10 | `5cf0d363d` | dense 9039 colors (assets/de.c3nav.droid-wave184-5cf0d363d.png) |
| `io.github.mouse233.localsendkotlin` | 2026-12-10 | `5cf0d363d` | dense 1022 colors (assets/io.github.mouse233.localsendkotlin-wave184-5cf0d363d.png) |
| `io.keepalive.android` | 2026-12-10 | `5cf0d363d` | dense 897 colors (assets/io.keepalive.android-wave184-5cf0d363d.png) |
| `com.sunilpaulmathew.snotz` | 2026-12-10 | `5cf0d363d` | REGRESSION SUSPECT: best 1127 -> 352 (assets/com.sunilpaulmathew.snotz-wave184-5cf0d363d-regressed.png) |
| `com.stoptheballs` | 2026-12-10 | `cc8f75d69` | dense 10829 colors (assets/com.stoptheballs-wave185-cc8f75d69.png) |
| `io.coinos.fdroid` | 2026-12-10 | `cc8f75d69` | dense 2549 colors (assets/io.coinos.fdroid-wave185-cc8f75d69.png) |
| `v4lpt.vpt.f006.yxn` | 2026-12-10 | `cc8f75d69` | dense 1034 colors (assets/v4lpt.vpt.f006.yxn-wave185-cc8f75d69.png) |
| `com.serwylo.babybook` | 2026-12-10 | `cc8f75d69` | REGRESSION SUSPECT: best 791 -> 267 (assets/com.serwylo.babybook-wave185-cc8f75d69-regressed.png) |
| com.saha.batchuninstaller | 40e07822d | list renders with real labels/icons/sizes — getApplicationLabel wired to the disk-cached corpus label scan |
| `trailence.org` | 2026-12-10 | `7feacf143` | dense 21751 colors (assets/trailence.org-wave186-7feacf143.png) |
| `com.asdoi.gymwen` | 2026-12-10 | `7feacf143` | dense 4965 colors (assets/com.asdoi.gymwen-wave186-7feacf143.png) |
| `org.exarhteam.iitc_mobile` | 2026-12-10 | `7feacf143` | dense 4897 colors (assets/org.exarhteam.iitc_mobile-wave186-7feacf143.png) |
| `ar.kevinroberts.nicotind` | 2026-12-10 | `f456bcd8b` | dense 17639 colors (assets/ar.kevinroberts.nicotind-wave187-f456bcd8b.png) |
| `de.cyberit.wasgeht` | 2026-12-10 | `f456bcd8b` | dense 2470 colors (assets/de.cyberit.wasgeht-wave187-f456bcd8b.png) |
| `io.jozo.prayerbook` | 2026-12-10 | `f456bcd8b` | dense 1970 colors (assets/io.jozo.prayerbook-wave187-f456bcd8b.png) |
| `io.github.kennethchoinfosec.haven` | 2026-12-10 | `43773460d` | dense 1515 colors (assets/io.github.kennethchoinfosec.haven-wave188-43773460d.png) |
| `com.tripperdee.salmontracker` | 2026-12-10 | `43773460d` | dense 1479 colors (assets/com.tripperdee.salmontracker-wave188-43773460d.png) |
| `uscartools.USTravelConverter` | 2026-12-10 | `43773460d` | dense 1318 colors (assets/uscartools.USTravelConverter-wave188-43773460d.png) |
| `eu.veldsoft.brainstonz` | 2026-12-10 | `46535e212` | dense 8527 colors (assets/eu.veldsoft.brainstonz-wave189-46535e212.png) |
| `com.markusborg.test` | 2026-12-10 | `46535e212` | dense 2487 colors (assets/com.markusborg.test-wave189-46535e212.png) |
| `io.github.u_20240816.trovepass` | 2026-12-10 | `46535e212` | dense 1483 colors (assets/io.github.u_20240816.trovepass-wave189-46535e212.png) |
| `com.example.booklistingapk` | 2026-12-10 | `23bfd8287` | dense 56456 colors (assets/com.example.booklistingapk-wave190-23bfd8287.png) |
| `com.sbv.linkdroid` | 2026-12-10 | `23bfd8287` | dense 2575 colors (assets/com.sbv.linkdroid-wave190-23bfd8287.png) |
| `de.pritcloud.appstow` | 2026-12-10 | `23bfd8287` | dense 1451 colors (assets/de.pritcloud.appstow-wave190-23bfd8287.png) |
| `io.github.double77x.radioscout` | 2026-12-10 | `4ac83c7db` | dense 2965 colors (assets/io.github.double77x.radioscout-wave191-4ac83c7db.png) |
| `app.xcy7e.contextium` | 2026-12-10 | `4ac83c7db` | dense 1835 colors (assets/app.xcy7e.contextium-wave191-4ac83c7db.png) |
| `com.al.countforme` | 2026-12-10 | `4ac83c7db` | dense 1282 colors (assets/com.al.countforme-wave191-4ac83c7db.png) |
| `org.afrikalan.tuxmath` | 2026-12-10 | `7e63636a0` | dense 50666 colors (assets/org.afrikalan.tuxmath-wave192-7e63636a0.png) |
| `io.github.ukpratik.lanternsudoku` | 2026-12-10 | `7e63636a0` | dense 1295 colors (assets/io.github.ukpratik.lanternsudoku-wave192-7e63636a0.png) |
| `com.daemon.ssh` | 2026-12-10 | `7e63636a0` | dense 972 colors (assets/com.daemon.ssh-wave192-7e63636a0.png) |
| `com.santiagorodriguez.countaway` | 2026-12-10 | `0ca101dc5` | dense 6897 colors (assets/com.santiagorodriguez.countaway-wave193-0ca101dc5.png) |
| `com.gianlu.dnshero` | 2026-12-10 | `0ca101dc5` | dense 913 colors (assets/com.gianlu.dnshero-wave193-0ca101dc5.png) |
| `com.opensetlist.app` | 2026-12-10 | `0ca101dc5` | dense 820 colors (assets/com.opensetlist.app-wave193-0ca101dc5.png) |
| `be.knars.netflixtoimdb` | 2026-12-10 | `fba7ea4d9` | dense 20148 colors (assets/be.knars.netflixtoimdb-wave194-fba7ea4d9.png) |
| `org.billthefarmer.print` | 2026-12-10 | `fba7ea4d9` | dense 752 colors (assets/org.billthefarmer.print-wave194-fba7ea4d9.png) |
| `org.openhab.habdroid` | 2026-12-10 | `fba7ea4d9` | dense 696 colors (assets/org.openhab.habdroid-wave194-fba7ea4d9.png) |
| `com.debojit.wallapp` | 2026-12-10 | `9bd8aa56a` | dense 31211 colors (assets/com.debojit.wallapp-wave195-9bd8aa56a.png) |
| `org.itishka.pointim` | 2026-12-10 | `9bd8aa56a` | dense 14630 colors (assets/org.itishka.pointim-wave195-9bd8aa56a.png) |
| `eu.quelltext.memory` | 2026-12-10 | `9bd8aa56a` | dense 7742 colors (assets/eu.quelltext.memory-wave195-9bd8aa56a.png) |
| `org.akvo.rsr.up` | 2026-12-10 | `834c7d8b5` | dense 1580 colors (assets/org.akvo.rsr.up-wave196-834c7d8b5.png) |
| `v4lpt.vpt.f036.esw` | 2026-12-10 | `834c7d8b5` | dense 1080 colors (assets/v4lpt.vpt.f036.esw-wave196-834c7d8b5.png) |
| `io.github.keco216.clockwork` | 2026-12-10 | `834c7d8b5` | dense 826 colors (assets/io.github.keco216.clockwork-wave196-834c7d8b5.png) |
| `com.otpextractor.secureotp` | 2026-12-10 | `57638225f` | dense 1868 colors (assets/com.otpextractor.secureotp-wave197-57638225f.png) |
| `com.reteget` | 2026-12-10 | `57638225f` | dense 1118 colors (assets/com.reteget-wave197-57638225f.png) |
| `com.anysoftkeyboard.languagepack.luxembourgish` | 2026-12-10 | `57638225f` | dense 1096 colors (assets/com.anysoftkeyboard.languagepack.luxembourgish-wave197-57638225f.png) |
| `net.osmtracker` | 2026-12-10 | `c236d6cdd` | dense 4364 colors (assets/net.osmtracker-wave198-c236d6cdd.png) |
| `org.asafonov.blockbuster` | 2026-12-10 | `c236d6cdd` | dense 2887 colors (assets/org.asafonov.blockbuster-wave198-c236d6cdd.png) |
| `de.duenndns.gmdice` | 2026-12-10 | `c236d6cdd` | dense 1153 colors (assets/de.duenndns.gmdice-wave198-c236d6cdd.png) |
| `io.github.choganhq.chogan` | 2026-12-10 | `1aeae19d3` | dense 1502 colors (assets/io.github.choganhq.chogan-wave199-1aeae19d3.png) |
| `org.sosalerter.app` | 2026-12-10 | `1aeae19d3` | dense 1183 colors (assets/org.sosalerter.app-wave199-1aeae19d3.png) |
| `org.esupportail.esupnfctagdroid` | 2026-12-10 | `1aeae19d3` | dense 835 colors (assets/org.esupportail.esupnfctagdroid-wave199-1aeae19d3.png) |
| `zatrit.skinbread` | 2026-12-10 | `1aeae19d3` | REGRESSION SUSPECT: best 346 -> 127 (assets/zatrit.skinbread-wave199-1aeae19d3-regressed.png) |
| `eu.veldsoft.tuty.fruty.slot` | 2026-12-10 | `c64d48e37` | dense 26615 colors (assets/eu.veldsoft.tuty.fruty.slot-wave200-c64d48e37.png) |
| `com.hos_dvk.easyphone.full` | 2026-12-10 | `c64d48e37` | dense 25249 colors (assets/com.hos_dvk.easyphone.full-wave200-c64d48e37.png) |
| `com.gravityplay` | 2026-12-10 | `c64d48e37` | dense 3007 colors (assets/com.gravityplay-wave200-c64d48e37.png) |
| `com.alexcantini.blockstv` | 2026-12-10 | `6a37130d7` | dense 88102 colors (assets/com.alexcantini.blockstv-wave201-6a37130d7.png) |
| `com.serwylo.babyphone` | 2026-12-10 | `6a37130d7` | dense 778 colors (assets/com.serwylo.babyphone-wave201-6a37130d7.png) |
| `com.bobek.compass` | 2026-12-10 | `6a37130d7` | dense 606 colors (assets/com.bobek.compass-wave201-6a37130d7.png) |
| `truewatcher.tower` | 2026-12-10 | `43a47bb9a` | dense 2115 colors (assets/truewatcher.tower-wave202-43a47bb9a.png) |
| `com.k2040.geojoystick` | 2026-12-10 | `43a47bb9a` | dense 1647 colors (assets/com.k2040.geojoystick-wave202-43a47bb9a.png) |
| `org.darknetcrawler.mobile` | 2026-12-10 | `43a47bb9a` | dense 1567 colors (assets/org.darknetcrawler.mobile-wave202-43a47bb9a.png) |
| `com.iyps` | 2026-12-10 | `43a47bb9a` | REGRESSION SUSPECT: best 458 -> 133 (assets/com.iyps-wave202-43a47bb9a-regressed.png) |
| `com.jacquesb.planetario_a` | 2026-12-10 | `540afe026` | dense 16511 colors (assets/com.jacquesb.planetario_a-wave203-540afe026.png) |
| `com.kingalex.kingpong` | 2026-12-10 | `540afe026` | dense 2288 colors (assets/com.kingalex.kingpong-wave203-540afe026.png) |
| `org.fossify.contacts` | 2026-12-10 | `540afe026` | dense 1062 colors (assets/org.fossify.contacts-wave203-540afe026.png) |
| `com.mooneva.app` | 2026-12-10 | `af5d2dabd` | dense 1899 colors (assets/com.mooneva.app-wave204-af5d2dabd.png) |
| `com.smorgasbork.hotdeath` | 2026-12-10 | `af5d2dabd` | dense 1740 colors (assets/com.smorgasbork.hotdeath-wave204-af5d2dabd.png) |
| `org.schabi.newpipe.localserver` | 2026-12-10 | `af5d2dabd` | dense 1582 colors (assets/org.schabi.newpipe.localserver-wave204-af5d2dabd.png) |
| `com.alaskalinuxuser.justchess` | 2026-12-10 | `0c63750fa` | dense 2697 colors (assets/com.alaskalinuxuser.justchess-wave205-0c63750fa.png) |
| `app.subster` | 2026-12-10 | `0c63750fa` | dense 1471 colors (assets/app.subster-wave205-0c63750fa.png) |
| `com.beemdevelopment.aegis` | 2026-12-10 | `0c63750fa` | dense 1428 colors (assets/com.beemdevelopment.aegis-wave205-0c63750fa.png) |
| `de.HS_Aalen.don` | 2026-12-10 | `da26860a0` | dense 12263 colors (assets/de.HS_Aalen.don-wave206-da26860a0.png) |
| `com.redblaster.hsl.main` | 2026-12-10 | `da26860a0` | dense 1309 colors (assets/com.redblaster.hsl.main-wave206-da26860a0.png) |
| `com.anysoftkeyboard.theme.ics` | 2026-12-10 | `da26860a0` | dense 1248 colors (assets/com.anysoftkeyboard.theme.ics-wave206-da26860a0.png) |
| `xyz.stignarnia.shelfly` | 2026-12-10 | `da26860a0` | REGRESSION SUSPECT: best 478 -> 107 (assets/xyz.stignarnia.shelfly-wave206-da26860a0-regressed.png) |
| `org.c_base.c_beam` | 2026-12-10 | `1446089dc` | dense 7046 colors (assets/org.c_base.c_beam-wave207-1446089dc.png) |
| `com.zaelio.app` | 2026-12-10 | `1446089dc` | dense 942 colors (assets/com.zaelio.app-wave207-1446089dc.png) |
| `com.fredhappyface.ewesticker` | 2026-12-10 | `1446089dc` | dense 832 colors (assets/com.fredhappyface.ewesticker-wave207-1446089dc.png) |
| `app.vger.voyager` | 2026-12-10 | `df9aa892e` | dense 38225 colors (assets/app.vger.voyager-wave208-df9aa892e.png) |
| `com.gurkenwerfer.calyx` | 2026-12-10 | `df9aa892e` | dense 2127 colors (assets/com.gurkenwerfer.calyx-wave208-df9aa892e.png) |
| `org.herrlado.ask.languagepack.slovak` | 2026-12-10 | `df9aa892e` | dense 1094 colors (assets/org.herrlado.ask.languagepack.slovak-wave208-df9aa892e.png) |
| `org.billthefarmer.melodeon` | 2026-12-10 | `fb5926f5b` | dense 19030 colors (assets/org.billthefarmer.melodeon-wave209-fb5926f5b.png) |
| `eu.veldsoft.vitosha.blackjack` | 2026-12-10 | `fb5926f5b` | dense 571 colors (assets/eu.veldsoft.vitosha.blackjack-wave209-fb5926f5b.png) |
| `dev.lutergs.sgaod` | 2026-12-10 | `fb5926f5b` | dense 528 colors (assets/dev.lutergs.sgaod-wave209-fb5926f5b.png) |
| `org.bitanon.studfinder` | 2026-12-10 | `805a62fc0` | dense 34477 colors (assets/org.bitanon.studfinder-wave210-805a62fc0.png) |
| `com.ashkanrafiee.librecontactsbackup` | 2026-12-10 | `805a62fc0` | dense 2272 colors (assets/com.ashkanrafiee.librecontactsbackup-wave210-805a62fc0.png) |
| `com.meshkachoutility` | 2026-12-10 | `805a62fc0` | dense 1931 colors (assets/com.meshkachoutility-wave210-805a62fc0.png) |
| `org.andstatus.game2048` | 2026-12-10 | `805a62fc0` | REGRESSION SUSPECT: best 378 -> 116 (assets/org.andstatus.game2048-wave210-805a62fc0-regressed.png) |
| `com.ciphernotes.twa` | 2026-12-10 | `805a62fc0` | REGRESSION SUSPECT: best 516 -> 107 (assets/com.ciphernotes.twa-wave210-805a62fc0-regressed.png) |
| `wtf.chihuahua.huallet` | 2026-12-10 | `109d2d4b3` | dense 1647 colors (assets/wtf.chihuahua.huallet-wave211-109d2d4b3.png) |
| `anonvpn.anon_next.android` | 2026-12-10 | `109d2d4b3` | dense 1343 colors (assets/anonvpn.anon_next.android-wave211-109d2d4b3.png) |
| `de.wivewa.android` | 2026-12-10 | `109d2d4b3` | dense 838 colors (assets/de.wivewa.android-wave211-109d2d4b3.png) |
| `timur.webrtc.check` | 2026-12-10 | `f8f8b1a84` | dense 7439 colors (assets/timur.webrtc.check-wave212-f8f8b1a84.png) |
| `com.keithvassallo.ncmediaprovider` | 2026-12-10 | `f8f8b1a84` | dense 922 colors (assets/com.keithvassallo.ncmediaprovider-wave212-f8f8b1a84.png) |
| `com.thomaskuenneth.mintime` | 2026-12-10 | `f8f8b1a84` | dense 464 colors (assets/com.thomaskuenneth.mintime-wave212-f8f8b1a84.png) |
| `eu.veldsoft.svarka.odds.calculator` | 2026-12-10 | `1700917ac` | dense 10856 colors (assets/eu.veldsoft.svarka.odds.calculator-wave213-1700917ac.png) |
| `cz.kyblsoft.meshcore.signaltester` | 2026-12-10 | `1700917ac` | dense 3046 colors (assets/cz.kyblsoft.meshcore.signaltester-wave213-1700917ac.png) |
| `dev.alexjyong.babbypaint` | 2026-12-10 | `1700917ac` | dense 1968 colors (assets/dev.alexjyong.babbypaint-wave213-1700917ac.png) |
| `com.debojitsantra.backlogtracker` | 2026-12-10 | `bae0819ac` | dense 4099 colors (assets/com.debojitsantra.backlogtracker-wave214-bae0819ac.png) |
| `dev.steamy.bitcointicker` | 2026-12-10 | `bae0819ac` | dense 1558 colors (assets/dev.steamy.bitcointicker-wave214-bae0819ac.png) |
| `com.securescreen.app` | 2026-12-10 | `bae0819ac` | dense 1159 colors (assets/com.securescreen.app-wave214-bae0819ac.png) |
| `com.github.trivialloop.scorehub` | 2026-12-10 | `4c4d590e1` | dense 18081 colors (assets/com.github.trivialloop.scorehub-wave215-4c4d590e1.png) |
| `com.wirelessalien.android.bhagavadgita` | 2026-12-10 | `4c4d590e1` | dense 12364 colors (assets/com.wirelessalien.android.bhagavadgita-wave215-4c4d590e1.png) |
| `io.github.nyxar77.pulse` | 2026-12-10 | `4c4d590e1` | dense 1521 colors (assets/io.github.nyxar77.pulse-wave215-4c4d590e1.png) |
| `com.imi.smartedge.sidebar.panel` | 2026-12-10 | `f76ced88c` | dense 2369 colors (assets/com.imi.smartedge.sidebar.panel-wave216-f76ced88c.png) |
| `com.tomer.poke.notifier` | 2026-12-10 | `f76ced88c` | dense 633 colors (assets/com.tomer.poke.notifier-wave216-f76ced88c.png) |
| `app.tally.expenses` | 2026-12-10 | `03f87210b` | dense 2183 colors (assets/app.tally.expenses-wave217-03f87210b.png) |
| `com.ashkanrafiee.libresmsbackup` | 2026-12-10 | `03f87210b` | dense 2102 colors (assets/com.ashkanrafiee.libresmsbackup-wave217-03f87210b.png) |
| `com.kolloware.hypezigapp` | 2026-12-10 | `03f87210b` | dense 909 colors (assets/com.kolloware.hypezigapp-wave217-03f87210b.png) |
| `com.ghstudios.android.mhgendatabase` | 2026-12-10 | `03f87210b` | REGRESSION SUSPECT: best 1382 -> 277 (assets/com.ghstudios.android.mhgendatabase-wave217-03f87210b-regressed.png) |
| `com.uli.bokyfivavahana2` | 2026-12-10 | `cab96ffbd` | dense 1359 colors (assets/com.uli.bokyfivavahana2-wave218-cab96ffbd.png) |
| `org.thosp.yourlocalweather` | 2026-12-10 | `cab96ffbd` | dense 1199 colors (assets/org.thosp.yourlocalweather-wave218-cab96ffbd.png) |
| `eu.roggstar.luigithehunter.batterycalibrate` | 2026-12-10 | `cab96ffbd` | dense 566 colors (assets/eu.roggstar.luigithehunter.batterycalibrate-wave218-cab96ffbd.png) |
| `io.github.leonidius20.recorder.lite` | 2026-12-10 | `cab96ffbd` | REGRESSION SUSPECT: best 538 -> 134 (assets/io.github.leonidius20.recorder.lite-wave218-cab96ffbd-regressed.png) |
| `free.rm.skytube.legacy.oss` | 2026-12-10 | `e914c6db2` | dense 75597 colors (assets/free.rm.skytube.legacy.oss-wave219-e914c6db2.png) |
| `starcom.snd` | 2026-12-10 | `e914c6db2` | dense 1944 colors (assets/starcom.snd-wave219-e914c6db2.png) |
| `com.anysoftkeyboard.languagepack.icelandic` | 2026-12-10 | `e914c6db2` | dense 538 colors (assets/com.anysoftkeyboard.languagepack.icelandic-wave219-e914c6db2.png) |
| `org.baitmooth.snow` | 2026-12-10 | `a1b3ce015` | dense 33871 colors (assets/org.baitmooth.snow-wave220-a1b3ce015.png) |
| `ar.kevinroberts.nicotind.tv` | 2026-12-10 | `a1b3ce015` | dense 17872 colors (assets/ar.kevinroberts.nicotind.tv-wave220-a1b3ce015.png) |
| `org.moire.opensudoku` | 2026-12-10 | `a1b3ce015` | dense 8694 colors (assets/org.moire.opensudoku-wave220-a1b3ce015.png) |
| `me.sujanpoudel.playdeals` | 2026-12-10 | `a1b3ce015` | REGRESSION SUSPECT: best 719 -> 116 (assets/me.sujanpoudel.playdeals-wave220-a1b3ce015-regressed.png) |
| `nl.devluuk.sleepywifi` | 2026-12-10 | `2408f1fbf` | dense 3139 colors (assets/nl.devluuk.sleepywifi-wave221-2408f1fbf.png) |
| `io.github.patrickric.connectfourstudio` | 2026-12-10 | `2408f1fbf` | dense 2059 colors (assets/io.github.patrickric.connectfourstudio-wave221-2408f1fbf.png) |
| `com.oriondev.moneywallet` | 2026-12-10 | `2408f1fbf` | dense 1435 colors (assets/com.oriondev.moneywallet-wave221-2408f1fbf.png) |
| `com.tunefriend.app` | 2026-12-10 | `985814dc6` | dense 2734 colors (assets/com.tunefriend.app-wave222-985814dc6.png) |
| `net.ebt.muzei.miyazaki` | 2026-12-10 | `985814dc6` | dense 1715 colors (assets/net.ebt.muzei.miyazaki-wave222-985814dc6.png) |
| `de.varengold.activeTAN` | 2026-12-10 | `985814dc6` | dense 1222 colors (assets/de.varengold.activeTAN-wave222-985814dc6.png) |
| `com.katsuyamaki.DroidOSFOSSKeyboardTrackpad` | 2026-12-10 | `985814dc6` | REGRESSION SUSPECT: best 1030 -> 256 (assets/com.katsuyamaki.DroidOSFOSSKeyboardTrackpad-wave222-985814dc6-regressed.png) |
| `xyz.blorpblorp.app` | 2026-12-10 | `c455c1f71` | dense 27467 colors (assets/xyz.blorpblorp.app-wave223-c455c1f71.png) |
| `com.bookstash.app` | 2026-12-10 | `c455c1f71` | dense 1508 colors (assets/com.bookstash.app-wave223-c455c1f71.png) |
| `com.rabbitcompany.passky` | 2026-12-10 | `c455c1f71` | dense 1461 colors (assets/com.rabbitcompany.passky-wave223-c455c1f71.png) |
| `org.ligi.materialteatimer` | 2026-12-10 | `f464b1d7d` | dense 34788 colors (assets/org.ligi.materialteatimer-wave224-f464b1d7d.png) |
| `eu.siacs.conversations` | 2026-12-10 | `f464b1d7d` | dense 1784 colors (assets/eu.siacs.conversations-wave224-f464b1d7d.png) |
| `barilyuk.batterytemperature` | 2026-12-10 | `f464b1d7d` | dense 749 colors (assets/barilyuk.batterytemperature-wave224-f464b1d7d.png) |
| `com.anysoftkeyboard.languagepack.catalan` | 2026-12-10 | `4e95ded24` | dense 5497 colors (assets/com.anysoftkeyboard.languagepack.catalan-wave225-4e95ded24.png) |
| `ai.agent1c.hitomi.open` | 2026-12-10 | `4e95ded24` | dense 1085 colors (assets/ai.agent1c.hitomi.open-wave225-4e95ded24.png) |
| `in.sunilpaulmathew.ashell` | 2026-12-10 | `4e95ded24` | dense 643 colors (assets/in.sunilpaulmathew.ashell-wave225-4e95ded24.png) |
| `in.sunilpaulmathew.ashell` | 2026-12-10 | `4e95ded24` | REGRESSION SUSPECT: best 1842 -> 643 (assets/in.sunilpaulmathew.ashell-wave225-4e95ded24-regressed.png) |
| `org.olgsoft.apipepanic` | 2026-12-10 | `4e95ded24` | REGRESSION SUSPECT: best 1020 -> 107 (assets/org.olgsoft.apipepanic-wave225-4e95ded24-regressed.png) |
| `io.github.zk_haunt.twistcubee` | 2026-12-11 | `3664f70c4` | dense 1111 colors (assets/io.github.zk_haunt.twistcubee-wave226-3664f70c4.png) |
| `com.example.notificationalerter` | 2026-12-11 | `3664f70c4` | dense 538 colors (assets/com.example.notificationalerter-wave226-3664f70c4.png) |
| `fr.mobdev.blooddonation` | 2026-12-11 | `3664f70c4` | dense 439 colors (assets/fr.mobdev.blooddonation-wave226-3664f70c4.png) |
| `app.solyto` | 2026-12-11 | `d3f6ee141` | dense 4230 colors (assets/app.solyto-wave227-d3f6ee141.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-11 | `d3f6ee141` | dense 4110 colors (assets/com.kingalexgilbert.kingpost-wave227-d3f6ee141.png) |
| `com.quaap.dodatheexploda` | 2026-12-11 | `d3f6ee141` | dense 4024 colors (assets/com.quaap.dodatheexploda-wave227-d3f6ee141.png) |
| `io.github.digitalvalut.logos` | 2026-12-11 | `71eee36a6` | dense 11731 colors (assets/io.github.digitalvalut.logos-wave228-71eee36a6.png) |
| `com.example.wiprober` | 2026-12-11 | `71eee36a6` | dense 1064 colors (assets/com.example.wiprober-wave228-71eee36a6.png) |
| `v4lpt.vpt.f012.ryp` | 2026-12-11 | `71eee36a6` | dense 738 colors (assets/v4lpt.vpt.f012.ryp-wave228-71eee36a6.png) |
| `com.kanedias.vanilla.coverfetch` | 2026-12-11 | `9c83b2686` | dense 11524 colors (assets/com.kanedias.vanilla.coverfetch-wave229-9c83b2686.png) |
| `barilyuk.mobilosignal` | 2026-12-11 | `9c83b2686` | dense 2356 colors (assets/barilyuk.mobilosignal-wave229-9c83b2686.png) |
| `dk.rpix.noter` | 2026-12-11 | `9c83b2686` | dense 997 colors (assets/dk.rpix.noter-wave229-9c83b2686.png) |
| `org.scoutant.rpn` | 2026-12-11 | `9c83b2686` | REGRESSION SUSPECT: best 570 -> 117 (assets/org.scoutant.rpn-wave229-9c83b2686-regressed.png) |
| `ca.leradar.app` | 2026-12-11 | `aa8a3b8b5` | dense 35204 colors (assets/ca.leradar.app-wave230-aa8a3b8b5.png) |
| `ru.ifproject.android.afr` | 2026-12-11 | `aa8a3b8b5` | dense 15706 colors (assets/ru.ifproject.android.afr-wave230-aa8a3b8b5.png) |
| `ua.com.radiokot.lnaddr2invoice` | 2026-12-11 | `aa8a3b8b5` | dense 2206 colors (assets/ua.com.radiokot.lnaddr2invoice-wave230-aa8a3b8b5.png) |
| `ch.joshuah.bibleverseapp` | 2026-12-11 | `aa8a3b8b5` | REGRESSION SUSPECT: best 786 -> 239 (assets/ch.joshuah.bibleverseapp-wave230-aa8a3b8b5-regressed.png) |
| `com.atr.hiit` | 2026-12-11 | `aa8a3b8b5` | REGRESSION SUSPECT: best 534 -> 126 (assets/com.atr.hiit-wave230-aa8a3b8b5-regressed.png) |
| `top.stevezmt.calsync` | 2026-12-11 | `aa8a3b8b5` | REGRESSION SUSPECT: best 1534 -> 611 (assets/top.stevezmt.calsync-wave230-aa8a3b8b5-regressed.png) |
| `com.burhanrashid52.photoediting` | 2026-12-11 | `6cf504d5d` | dense 40025 colors (assets/com.burhanrashid52.photoediting-wave231-6cf504d5d.png) |
| `com.saiga.find.messagefinder` | 2026-12-11 | `6cf504d5d` | dense 8172 colors (assets/com.saiga.find.messagefinder-wave231-6cf504d5d.png) |
| `com.npes87184.s2tdroid.donate` | 2026-12-11 | `6cf504d5d` | dense 3959 colors (assets/com.npes87184.s2tdroid.donate-wave231-6cf504d5d.png) |
| `com.maze_squirrel` | 2026-12-11 | `fbe0e04fc` | dense 6824 colors (assets/com.maze_squirrel-wave232-fbe0e04fc.png) |
| `com.anysoftkeyboard.languagepack.hindi` | 2026-12-11 | `fbe0e04fc` | dense 1094 colors (assets/com.anysoftkeyboard.languagepack.hindi-wave232-fbe0e04fc.png) |
| `com.akylas.enforcedoze` | 2026-12-11 | `fbe0e04fc` | dense 618 colors (assets/com.akylas.enforcedoze-wave232-fbe0e04fc.png) |
| `org.fossify.gallery` | 2026-12-11 | `97cc2dda7` | dense 2883 colors (assets/org.fossify.gallery-wave233-97cc2dda7.png) |
| `com.smartfind.app` | 2026-12-11 | `97cc2dda7` | dense 1079 colors (assets/com.smartfind.app-wave233-97cc2dda7.png) |
| `ca.farrelltonsolar.classic` | 2026-12-11 | `97cc2dda7` | dense 1018 colors (assets/ca.farrelltonsolar.classic-wave233-97cc2dda7.png) |
| `org.ligi.passandroid` | 2026-12-11 | `97cc2dda7` | REGRESSION SUSPECT: best 1602 -> 444 (assets/org.ligi.passandroid-wave233-97cc2dda7-regressed.png) |
| `eu.veldsoft.vitoshadm` | 2026-12-11 | `f1a6910b9` | dense 65243 colors (assets/eu.veldsoft.vitoshadm-wave234-f1a6910b9.png) |
| `io.github.hathibelagal.mykanji` | 2026-12-11 | `f1a6910b9` | dense 5249 colors (assets/io.github.hathibelagal.mykanji-wave234-f1a6910b9.png) |
| `com.iceout.app` | 2026-12-11 | `f1a6910b9` | dense 1962 colors (assets/com.iceout.app-wave234-f1a6910b9.png) |
| `com.noirgym.app` | 2026-12-11 | `179a94cdb` | dense 18660 colors (assets/com.noirgym.app-wave236-179a94cdb.png) |
| `com.ashkanrafiee.libresmsbackup` | 2026-12-11 | `179a94cdb` | dense 2208 colors (assets/com.ashkanrafiee.libresmsbackup-wave236-179a94cdb.png) |
| `com.cax.pmk.ext` | 2026-12-11 | `179a94cdb` | dense 1277 colors (assets/com.cax.pmk.ext-wave236-179a94cdb.png) |
| `com.commit451.gitlab` | 2026-12-11 | `4e6b024a9` | dense 1607 colors (assets/com.commit451.gitlab-wave237-4e6b024a9.png) |
| `dev.atajan.lingva_android` | 2026-12-11 | `4e6b024a9` | dense 1564 colors (assets/dev.atajan.lingva_android-wave237-4e6b024a9.png) |
| `app.subster` | 2026-12-11 | `4e6b024a9` | dense 1561 colors (assets/app.subster-wave237-4e6b024a9.png) |
| `com.k2040.escaagnellis` | 2026-12-11 | `7db31f2d3` | dense 1795 colors (assets/com.k2040.escaagnellis-wave238-7db31f2d3.png) |
| `com.voyagerfiles` | 2026-12-11 | `7db31f2d3` | dense 1472 colors (assets/com.voyagerfiles-wave238-7db31f2d3.png) |
| `xyz.cmcdaniel.localcrop` | 2026-12-11 | `7db31f2d3` | dense 1450 colors (assets/xyz.cmcdaniel.localcrop-wave238-7db31f2d3.png) |
| `org.asafonov.accelerace` | 2026-12-11 | `e58e96ae5` | dense 10285 colors (assets/org.asafonov.accelerace-wave239-e58e96ae5.png) |
| `app.rapidsplit` | 2026-12-11 | `e58e96ae5` | dense 2816 colors (assets/app.rapidsplit-wave239-e58e96ae5.png) |
| `org.mhatta.rakkyo` | 2026-12-11 | `e58e96ae5` | dense 1338 colors (assets/org.mhatta.rakkyo-wave239-e58e96ae5.png) |
| `website.leifs.delta.foss` | 2026-12-11 | `62969abdd` | dense 2407 colors (assets/website.leifs.delta.foss-wave240-62969abdd.png) |
| `crypto.o0o0o0o0o.games.blackjack` | 2026-12-11 | `62969abdd` | dense 1122 colors (assets/crypto.o0o0o0o0o.games.blackjack-wave240-62969abdd.png) |
| `com.blueapps.egyptianwriter` | 2026-12-11 | `62969abdd` | dense 1040 colors (assets/com.blueapps.egyptianwriter-wave240-62969abdd.png) |
| `com.debojit.wallapp` | 2026-12-11 | `fc839a336` | dense 31251 colors (assets/com.debojit.wallapp-wave241-fc839a336.png) |
| `com.tripperdee.salmontracker` | 2026-12-11 | `fc839a336` | dense 1402 colors (assets/com.tripperdee.salmontracker-wave241-fc839a336.png) |
| `v4lpt.vpt.i018.vpc` | 2026-12-11 | `fc839a336` | dense 1061 colors (assets/v4lpt.vpt.i018.vpc-wave241-fc839a336.png) |
| `io.github.jeffin_v.apiflow` | 2026-12-11 | `4adb706f1` | dense 1944 colors (assets/io.github.jeffin_v.apiflow-wave242-4adb706f1.png) |
| `org.blitzortung.android.app` | 2026-12-11 | `4adb706f1` | dense 1191 colors (assets/org.blitzortung.android.app-wave242-4adb706f1.png) |
| `com.benarmstead.simplecooking` | 2026-12-11 | `4adb706f1` | dense 890 colors (assets/com.benarmstead.simplecooking-wave242-4adb706f1.png) |
| `trailence.org` | 2026-12-11 | `134e9ee78` | dense 21615 colors (assets/trailence.org-wave243-134e9ee78.png) |
| `com.santiagorodriguez.countaway` | 2026-12-11 | `134e9ee78` | dense 7012 colors (assets/com.santiagorodriguez.countaway-wave243-134e9ee78.png) |
| `com.rabbitcompany.passky` | 2026-12-11 | `134e9ee78` | dense 1576 colors (assets/com.rabbitcompany.passky-wave243-134e9ee78.png) |
| `de.kaffeemitkoffein.feinstaubwidget` | 2026-12-11 | `aef9a0f30` | dense 21070 colors (assets/de.kaffeemitkoffein.feinstaubwidget-wave244-aef9a0f30.png) |
| `cz.kyblsoft.meshcore.signaltester` | 2026-12-11 | `aef9a0f30` | dense 3179 colors (assets/cz.kyblsoft.meshcore.signaltester-wave244-aef9a0f30.png) |
| `com.plum0.jabralibre` | 2026-12-11 | `aef9a0f30` | dense 1209 colors (assets/com.plum0.jabralibre-wave244-aef9a0f30.png) |
| `com.katsuyamaki.DroidOSFOSSKeyboardTrackpad` | 2026-12-11 | `aef9a0f30` | REGRESSION SUSPECT: best 1030 -> 296 (assets/com.katsuyamaki.DroidOSFOSSKeyboardTrackpad-wave244-aef9a0f30-regressed.png) |
| `org.secuso.privacyfriendlytapemeasure` | 2026-12-11 | `f2b3f9adc` | dense 7080 colors (assets/org.secuso.privacyfriendlytapemeasure-wave245-f2b3f9adc.png) |
| `com.mooneva.app` | 2026-12-11 | `f2b3f9adc` | dense 2007 colors (assets/com.mooneva.app-wave245-f2b3f9adc.png) |
| `dev.lutergs.sgaod` | 2026-12-11 | `f2b3f9adc` | dense 636 colors (assets/dev.lutergs.sgaod-wave245-f2b3f9adc.png) |
| `eu.veldsoft.tuty.fruty.slot` | 2026-12-11 | `e64d46479` | dense 26657 colors (assets/eu.veldsoft.tuty.fruty.slot-wave246-e64d46479.png) |
| `org.disroot.disrootapp` | 2026-12-11 | `e64d46479` | dense 1500 colors (assets/org.disroot.disrootapp-wave246-e64d46479.png) |
| `page.ooooo.geoshare` | 2026-12-11 | `e64d46479` | dense 1312 colors (assets/page.ooooo.geoshare-wave246-e64d46479.png) |
| `org.schabi.newpipe` | 2026-12-11 | `12894666b` | dense 34547 colors (assets/org.schabi.newpipe-wave247-12894666b.png) |
| `eu.veldsoft.fish.rings` | 2026-12-11 | `12894666b` | dense 5914 colors (assets/eu.veldsoft.fish.rings-wave247-12894666b.png) |
| `com.daemon.ssh` | 2026-12-11 | `12894666b` | dense 906 colors (assets/com.daemon.ssh-wave247-12894666b.png) |
| `com.bri1.soundbored2` | 2026-12-11 | `0bb330c9d` | dense 8860 colors (assets/com.bri1.soundbored2-wave248-0bb330c9d.png) |
| `com.maze_squirrel` | 2026-12-11 | `0bb330c9d` | dense 6930 colors (assets/com.maze_squirrel-wave248-0bb330c9d.png) |
| `ca.vaults.randomlydie` | 2026-12-11 | `0bb330c9d` | dense 1614 colors (assets/ca.vaults.randomlydie-wave248-0bb330c9d.png) |
| `at.h4x.awhip` | 2026-12-11 | `4d163507d` | dense 3356 colors (assets/at.h4x.awhip-wave249-4d163507d.png) |
| `com.alaskalinuxuser.rilcontrol` | 2026-12-11 | `4d163507d` | dense 1854 colors (assets/com.alaskalinuxuser.rilcontrol-wave249-4d163507d.png) |
| `com.anysoftkeyboard.languagepack.dutch_oss` | 2026-12-11 | `4d163507d` | dense 1136 colors (assets/com.anysoftkeyboard.languagepack.dutch_oss-wave249-4d163507d.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-11 | `bfdda1b63` | dense 42955 colors (assets/io.github.jens_3.socialdeductiongame-wave250-bfdda1b63.png) |
| `com.pierreduchemin.smsforward` | 2026-12-11 | `bfdda1b63` | dense 1336 colors (assets/com.pierreduchemin.smsforward-wave250-bfdda1b63.png) |
| `com.thirtydegreesray.openhub` | 2026-12-11 | `bfdda1b63` | dense 1023 colors (assets/com.thirtydegreesray.openhub-wave250-bfdda1b63.png) |
| `com.hos_dvk.easyphone.full` | 2026-12-11 | `6a59b186b` | dense 25014 colors (assets/com.hos_dvk.easyphone.full-wave251-6a59b186b.png) |
| `io.coinos.fdroid` | 2026-12-11 | `6a59b186b` | dense 2549 colors (assets/io.coinos.fdroid-wave251-6a59b186b.png) |
| `at.tomtasche.reader` | 2026-12-11 | `6a59b186b` | dense 1076 colors (assets/at.tomtasche.reader-wave251-6a59b186b.png) |
| `org.scoutant.rpn` | 2026-12-11 | `6a59b186b` | REGRESSION SUSPECT: best 570 -> 200 (assets/org.scoutant.rpn-wave251-6a59b186b-regressed.png) |
| `org.moire.opensudoku` | 2026-12-11 | `9fed6b1bd` | dense 8792 colors (assets/org.moire.opensudoku-wave252-9fed6b1bd.png) |
| `net.stargw.applist` | 2026-12-11 | `9fed6b1bd` | dense 3017 colors (assets/net.stargw.applist-wave252-9fed6b1bd.png) |
| `com.app.missednotificationsreminder` | 2026-12-11 | `9fed6b1bd` | dense 1020 colors (assets/com.app.missednotificationsreminder-wave252-9fed6b1bd.png) |
| `com.anysoftkeyboard.languagepack.arabic` | 2026-12-11 | `455080db3` | dense 4992 colors (assets/com.anysoftkeyboard.languagepack.arabic-wave253-455080db3.png) |
| `org.herrlado.ask.languagepack.czech` | 2026-12-11 | `455080db3` | dense 4971 colors (assets/org.herrlado.ask.languagepack.czech-wave253-455080db3.png) |
| `net.ebt.muzei.miyazaki` | 2026-12-11 | `455080db3` | dense 1806 colors (assets/net.ebt.muzei.miyazaki-wave253-455080db3.png) |
| `com.smorgasbork.hotdeath` | 2026-12-11 | `72b8f0710` | dense 1974 colors (assets/com.smorgasbork.hotdeath-wave254-72b8f0710.png) |
| `com.cookiegames.smartcookie` | 2026-12-11 | `72b8f0710` | dense 1838 colors (assets/com.cookiegames.smartcookie-wave254-72b8f0710.png) |
| `io.gitlab.listentogether` | 2026-12-11 | `72b8f0710` | dense 1572 colors (assets/io.gitlab.listentogether-wave254-72b8f0710.png) |
| `io.github.acidefluorhydrique.geminiassist` | 2026-12-11 | `bb16863b1` | dense 46615 colors (assets/io.github.acidefluorhydrique.geminiassist-wave255-bb16863b1.png) |
| `io.github.cinocinorob.gruzzolo` | 2026-12-11 | `bb16863b1` | dense 17779 colors (assets/io.github.cinocinorob.gruzzolo-wave255-bb16863b1.png) |
| `io.github.patrickric.connectfourstudio` | 2026-12-11 | `bb16863b1` | dense 2211 colors (assets/io.github.patrickric.connectfourstudio-wave255-bb16863b1.png) |
| `app.vger.voyager` | 2026-12-11 | `9877961ea` | dense 90620 colors (assets/app.vger.voyager-wave256-9877961ea.png) |
| `org.ligi.materialteatimer` | 2026-12-11 | `9877961ea` | dense 36508 colors (assets/org.ligi.materialteatimer-wave256-9877961ea.png) |
| `com.jacquesb.planetario_a` | 2026-12-11 | `9877961ea` | dense 16562 colors (assets/com.jacquesb.planetario_a-wave256-9877961ea.png) |
| `org.woheller69.arity` | 2026-12-11 | `9877961ea` | REGRESSION SUSPECT: best 1205 -> 267 (assets/org.woheller69.arity-wave256-9877961ea-regressed.png) |
| `dev.alexjyong.babbypaint` | 2026-12-11 | `1e93b44fa` | dense 1968 colors (assets/dev.alexjyong.babbypaint-wave257-1e93b44fa.png) |
| `com.quaap.phonefonefun` | 2026-12-11 | `1e93b44fa` | dense 1694 colors (assets/com.quaap.phonefonefun-wave257-1e93b44fa.png) |
| `com.babytouchlock` | 2026-12-11 | `1e93b44fa` | dense 1524 colors (assets/com.babytouchlock-wave257-1e93b44fa.png) |
| `ar.kevinroberts.nicotind.tv` | 2026-12-11 | `d87969952` | dense 17890 colors (assets/ar.kevinroberts.nicotind.tv-wave258-d87969952.png) |
| `de.beisteiners.spieleblock` | 2026-12-11 | `d87969952` | dense 1257 colors (assets/de.beisteiners.spieleblock-wave258-d87969952.png) |
| `io.simplelogin.android.fdroid` | 2026-12-11 | `d87969952` | dense 1055 colors (assets/io.simplelogin.android.fdroid-wave258-d87969952.png) |
| `io.github.dorumrr.de1984` | 2026-12-11 | `e46306b55` | dense 4792 colors (assets/io.github.dorumrr.de1984-wave259-e46306b55.png) |
| `com.redblaster.hsl.main` | 2026-12-11 | `e46306b55` | dense 1333 colors (assets/com.redblaster.hsl.main-wave259-e46306b55.png) |
| `com.jellodog.chat` | 2026-12-11 | `e46306b55` | dense 1328 colors (assets/com.jellodog.chat-wave259-e46306b55.png) |
| `org.fossify.gallery` | 2026-12-11 | `da72935cc` | dense 2747 colors (assets/org.fossify.gallery-wave260-da72935cc.png) |
| `org.asafonov.weather` | 2026-12-11 | `da72935cc` | dense 993 colors (assets/org.asafonov.weather-wave260-da72935cc.png) |
| `groomiac.voicemailplayer` | 2026-12-11 | `da72935cc` | dense 924 colors (assets/groomiac.voicemailplayer-wave260-da72935cc.png) |
| `org.exarhteam.iitc_mobile` | 2026-12-11 | `1b1655322` | dense 4794 colors (assets/org.exarhteam.iitc_mobile-wave261-1b1655322.png) |
| `com.otpextractor.secureotp` | 2026-12-11 | `1b1655322` | dense 1773 colors (assets/com.otpextractor.secureotp-wave261-1b1655322.png) |
| `net.stargw.contactsimport` | 2026-12-11 | `1b1655322` | dense 1441 colors (assets/net.stargw.contactsimport-wave261-1b1655322.png) |
| `de.live.gdev.timetracker` | 2026-12-11 | `1b1655322` | REGRESSION SUSPECT: best 1352 -> 211 (assets/de.live.gdev.timetracker-wave261-1b1655322-regressed.png) |
| `net.xtlive.EDL.Dashboard` | 2026-12-11 | `1b1655322` | REGRESSION SUSPECT: best 1459 -> 265 (assets/net.xtlive.EDL.Dashboard-wave261-1b1655322-regressed.png) |
| `net.stargw.fok` | 2026-12-11 | `8f3b2ae4e` | dense 2010 colors (assets/net.stargw.fok-wave262-8f3b2ae4e.png) |
| `xyz.hisname.fireflyiii` | 2026-12-11 | `8f3b2ae4e` | dense 662 colors (assets/xyz.hisname.fireflyiii-wave262-8f3b2ae4e.png) |
| `de.huttersoft.mightyalarmclock` | 2026-12-11 | `8f3b2ae4e` | dense 552 colors (assets/de.huttersoft.mightyalarmclock-wave262-8f3b2ae4e.png) |
| `com.kasette.app` | 2026-12-11 | `c853d661b` | dense 2245 colors (assets/com.kasette.app-wave263-c853d661b.png) |
| `de.felixnuesse.disky` | 2026-12-11 | `c853d661b` | dense 1078 colors (assets/de.felixnuesse.disky-wave263-c853d661b.png) |
| `org.dkf.jmule` | 2026-12-11 | `c853d661b` | dense 921 colors (assets/org.dkf.jmule-wave263-c853d661b.png) |
| `io.jozo.prayerbook` | 2026-12-11 | `28e5f6113` | dense 1970 colors (assets/io.jozo.prayerbook-wave264-28e5f6113.png) |
| `tw.com.daxia.virtualsoftkeys` | 2026-12-11 | `28e5f6113` | dense 854 colors (assets/tw.com.daxia.virtualsoftkeys-wave264-28e5f6113.png) |
| `nodomain.xabd.privacyscanner` | 2026-12-11 | `28e5f6113` | dense 716 colors (assets/nodomain.xabd.privacyscanner-wave264-28e5f6113.png) |
| `me.sujanpoudel.playdeals` | 2026-12-11 | `28e5f6113` | REGRESSION SUSPECT: best 719 -> 238 (assets/me.sujanpoudel.playdeals-wave264-28e5f6113-regressed.png) |
| `io.jozo.prayerbook` | 2026-12-11 | `4575150da` | dense 1970 colors (assets/io.jozo.prayerbook-wave264-4575150da.png) |
| `tw.com.daxia.virtualsoftkeys` | 2026-12-11 | `4575150da` | dense 854 colors (assets/tw.com.daxia.virtualsoftkeys-wave264-4575150da.png) |
| `nodomain.xabd.privacyscanner` | 2026-12-11 | `4575150da` | dense 716 colors (assets/nodomain.xabd.privacyscanner-wave264-4575150da.png) |
| `me.sujanpoudel.playdeals` | 2026-12-11 | `4575150da` | REGRESSION SUSPECT: best 719 -> 238 (assets/me.sujanpoudel.playdeals-wave264-4575150da-regressed.png) |
| `org.c_base.c_beam` | 2026-12-11 | `cbe842a1b` | dense 7193 colors (assets/org.c_base.c_beam-wave265-cbe842a1b.png) |
| `com.anysoftkeyboard.languagepack.slovene` | 2026-12-11 | `cbe842a1b` | dense 1341 colors (assets/com.anysoftkeyboard.languagepack.slovene-wave265-cbe842a1b.png) |
| `org.vinaygopinath.launchchat` | 2026-12-11 | `cbe842a1b` | dense 847 colors (assets/org.vinaygopinath.launchchat-wave265-cbe842a1b.png) |
| `fr.ign.geoportail` | 2026-12-11 | `1912a7ba2` | dense 14658 colors (assets/fr.ign.geoportail-wave266-1912a7ba2.png) |
| `com.supershopaholic` | 2026-12-11 | `1912a7ba2` | dense 4739 colors (assets/com.supershopaholic-wave266-1912a7ba2.png) |
| `com.debojitsantra.backlogtracker` | 2026-12-11 | `1912a7ba2` | dense 4224 colors (assets/com.debojitsantra.backlogtracker-wave266-1912a7ba2.png) |
| `org.ligi.passandroid` | 2026-12-11 | `1912a7ba2` | REGRESSION SUSPECT: best 1602 -> 475 (assets/org.ligi.passandroid-wave266-1912a7ba2-regressed.png) |
| `free.rm.skytube.legacy.oss` | 2026-12-11 | `2abce7b44` | dense 58191 colors (assets/free.rm.skytube.legacy.oss-wave267-2abce7b44.png) |
| `com.kanedias.vanilla.coverfetch` | 2026-12-11 | `2abce7b44` | dense 11618 colors (assets/com.kanedias.vanilla.coverfetch-wave267-2abce7b44.png) |
| `x653.bullseye` | 2026-12-11 | `2abce7b44` | dense 9514 colors (assets/x653.bullseye-wave267-2abce7b44.png) |
| `com.easyfitness` | 2026-12-11 | `3cd46be67` | dense 9615 colors (assets/com.easyfitness-wave268-3cd46be67.png) |
| `me.lecaro.breakout` | 2026-12-11 | `3cd46be67` | dense 3043 colors (assets/me.lecaro.breakout-wave268-3cd46be67.png) |
| `de.cyberit.wasgeht` | 2026-12-11 | `3cd46be67` | dense 2470 colors (assets/de.cyberit.wasgeht-wave268-3cd46be67.png) |
| `com.aerotoad.thud` | 2026-12-11 | `adf8f07d0` | dense 36935 colors (assets/com.aerotoad.thud-wave269-adf8f07d0.png) |
| `com.meshkachoutility` | 2026-12-11 | `adf8f07d0` | dense 2076 colors (assets/com.meshkachoutility-wave269-adf8f07d0.png) |
| `com.example.timenotification` | 2026-12-11 | `adf8f07d0` | dense 2059 colors (assets/com.example.timenotification-wave269-adf8f07d0.png) |
| `org.stendhalgame.client` | 2026-12-11 | `adf8f07d0` | REGRESSION SUSPECT: best 53010 -> 205 (assets/org.stendhalgame.client-wave269-adf8f07d0-regressed.png) |
| `org.anothermonitor` | 2026-12-11 | `2c88ed10d` | dense 1563 colors (assets/org.anothermonitor-wave270-2c88ed10d.png) |
| `io.github.acidefluorhydrique.carrot` | 2026-12-11 | `2c88ed10d` | dense 1187 colors (assets/io.github.acidefluorhydrique.carrot-wave270-2c88ed10d.png) |
| `v4lpt.vpt.pwg` | 2026-12-11 | `2c88ed10d` | dense 1109 colors (assets/v4lpt.vpt.pwg-wave270-2c88ed10d.png) |
| `uk.megalith.lidar` | 2026-12-11 | `1db4b8b65` | dense 17832 colors (assets/uk.megalith.lidar-wave271-1db4b8b65.png) |
| `in.sunilpaulmathew.izzyondroid` | 2026-12-11 | `1db4b8b65` | dense 1352 colors (assets/in.sunilpaulmathew.izzyondroid-wave271-1db4b8b65.png) |
| `org.og8.a1tox` | 2026-12-11 | `1db4b8b65` | dense 1047 colors (assets/org.og8.a1tox-wave271-1db4b8b65.png) |
| `com.atr.hiit` | 2026-12-11 | `1db4b8b65` | REGRESSION SUSPECT: best 534 -> 189 (assets/com.atr.hiit-wave271-1db4b8b65-regressed.png) |
| `io.github.mouse233.localsendkotlin` | 2026-12-11 | `ad658bfac` | dense 971 colors (assets/io.github.mouse233.localsendkotlin-wave272-ad658bfac.png) |
| `com.aptasystems.dicewarepasswordgenerator` | 2026-12-11 | `ad658bfac` | dense 818 colors (assets/com.aptasystems.dicewarepasswordgenerator-wave272-ad658bfac.png) |
| `com.github.muellerma.nfcreader` | 2026-12-11 | `ad658bfac` | dense 688 colors (assets/com.github.muellerma.nfcreader-wave272-ad658bfac.png) |
| `com.github.trivialloop.scorehub` | 2026-12-11 | `e75b8b3d5` | dense 18004 colors (assets/com.github.trivialloop.scorehub-wave273-e75b8b3d5.png) |
| `com.quaap.dodatheexploda` | 2026-12-11 | `e75b8b3d5` | dense 4137 colors (assets/com.quaap.dodatheexploda-wave273-e75b8b3d5.png) |
| `org.tengel.timescale` | 2026-12-11 | `e75b8b3d5` | dense 2284 colors (assets/org.tengel.timescale-wave273-e75b8b3d5.png) |
| `com.anysoftkeyboard.languagepack.hindi` | 2026-12-11 | `1798fe2c1` | dense 1338 colors (assets/com.anysoftkeyboard.languagepack.hindi-wave274-1798fe2c1.png) |
| `in.sunilpaulmathew.ashell` | 2026-12-11 | `1798fe2c1` | dense 849 colors (assets/in.sunilpaulmathew.ashell-wave274-1798fe2c1.png) |
| `de.toshsoft.tsvnc` | 2026-12-11 | `1798fe2c1` | dense 704 colors (assets/de.toshsoft.tsvnc-wave274-1798fe2c1.png) |
| `com.ubergeek42.WeechatAndroid` | 2026-12-11 | `e99ff1fa1` | dense 544 colors (assets/com.ubergeek42.WeechatAndroid-wave275-e99ff1fa1.png) |
| `solar.orrery.android` | 2026-12-11 | `e99ff1fa1` | REGRESSION SUSPECT: best 1034 -> 271 (assets/solar.orrery.android-wave275-e99ff1fa1-regressed.png) |
| `info.metadude.android.cccamp.schedule` | 2026-12-11 | `4a5217499` | dense 4419 colors (assets/info.metadude.android.cccamp.schedule-wave276-4a5217499.png) |
| `com.smartfind.app` | 2026-12-11 | `4a5217499` | dense 1132 colors (assets/com.smartfind.app-wave276-4a5217499.png) |
| `com.kolloware.hypezigapp` | 2026-12-11 | `4a5217499` | dense 942 colors (assets/com.kolloware.hypezigapp-wave276-4a5217499.png) |
| `com.burhanrashid52.photoediting` | 2026-12-11 | `4a5217499` | REGRESSION SUSPECT: best 40025 -> 429 (assets/com.burhanrashid52.photoediting-wave276-4a5217499-regressed.png) |
| `de.HS_Aalen.don` | 2026-12-11 | `fb4231be9` | dense 12305 colors (assets/de.HS_Aalen.don-wave277-fb4231be9.png) |
| `org.strawberryforum.argentum` | 2026-12-11 | `fb4231be9` | dense 8710 colors (assets/org.strawberryforum.argentum-wave277-fb4231be9.png) |
| `io.kuenzler.whatsappwebtogo` | 2026-12-11 | `fb4231be9` | dense 5331 colors (assets/io.kuenzler.whatsappwebtogo-wave277-fb4231be9.png) |
| `dk.dustytales.sixshooter` | 2026-12-11 | `263e14ee6` | dense 18594 colors (assets/dk.dustytales.sixshooter-wave278-263e14ee6.png) |
| `v4lpt.vpt.f036.esw` | 2026-12-11 | `263e14ee6` | dense 1186 colors (assets/v4lpt.vpt.f036.esw-wave278-263e14ee6.png) |
| `io.oversec.one` | 2026-12-11 | `263e14ee6` | dense 935 colors (assets/io.oversec.one-wave278-263e14ee6.png) |
| `org.olgsoft.apipepanic` | 2026-12-11 | `263e14ee6` | REGRESSION SUSPECT: best 1020 -> 204 (assets/org.olgsoft.apipepanic-wave278-263e14ee6-regressed.png) |
| `org.secuso.privacyfriendlypausinghealthily` | 2026-12-11 | `263e14ee6` | REGRESSION SUSPECT: best 737 -> 268 (assets/org.secuso.privacyfriendlypausinghealthily-wave278-263e14ee6-regressed.png) |
| `com.sbv.linkdroid` | 2026-12-11 | `9f537c642` | dense 2347 colors (assets/com.sbv.linkdroid-wave279-9f537c642.png) |
| `org.darknetcrawler.mobile` | 2026-12-11 | `9f537c642` | dense 1677 colors (assets/org.darknetcrawler.mobile-wave279-9f537c642.png) |
| `de.pritcloud.appstow` | 2026-12-11 | `9f537c642` | dense 1554 colors (assets/de.pritcloud.appstow-wave279-9f537c642.png) |
| `de.z11.roboyard` | 2026-12-11 | `9f537c642` | REGRESSION SUSPECT: best 1064 -> 228 (assets/de.z11.roboyard-wave279-9f537c642-regressed.png) |
| `com.julij.arsovreme` | 2026-12-11 | `59d1c94a5` | dense 2562 colors (assets/com.julij.arsovreme-wave280-59d1c94a5.png) |
| `com.swatian.oceannex.free` | 2026-12-11 | `59d1c94a5` | dense 1643 colors (assets/com.swatian.oceannex.free-wave280-59d1c94a5.png) |
| `me.zakharenka.sudoku` | 2026-12-11 | `59d1c94a5` | dense 1247 colors (assets/me.zakharenka.sudoku-wave280-59d1c94a5.png) |
| `io.nandandesai.privacybreacher` | 2026-12-11 | `59d1c94a5` | REGRESSION SUSPECT: best 1455 -> 261 (assets/io.nandandesai.privacybreacher-wave280-59d1c94a5-regressed.png) |
| `com.github.niccokunzmann.hanumanchalisa` | 2026-12-11 | `5be4a9e09` | dense 179174 colors (assets/com.github.niccokunzmann.hanumanchalisa-wave281-5be4a9e09.png) |
| `com.oriondev.moneywallet` | 2026-12-11 | `5be4a9e09` | dense 1584 colors (assets/com.oriondev.moneywallet-wave281-5be4a9e09.png) |
| `codes.swistak.batterymonitor` | 2026-12-11 | `5be4a9e09` | dense 1511 colors (assets/codes.swistak.batterymonitor-wave281-5be4a9e09.png) |
| `org.billthefarmer.accordion` | 2026-12-11 | `3372c1ed1` | dense 18500 colors (assets/org.billthefarmer.accordion-wave282-3372c1ed1.png) |
| `eu.quelltext.memory` | 2026-12-11 | `3372c1ed1` | dense 8303 colors (assets/eu.quelltext.memory-wave282-3372c1ed1.png) |
| `com.blogspot.e_kanivets.moneytracker` | 2026-12-11 | `3372c1ed1` | dense 920 colors (assets/com.blogspot.e_kanivets.moneytracker-wave282-3372c1ed1.png) |
| `eu.veldsoft.colors.overflow` | 2026-12-11 | `3372c1ed1` | REGRESSION SUSPECT: best 1277 -> 292 (assets/eu.veldsoft.colors.overflow-wave282-3372c1ed1-regressed.png) |
| `com.alexcantini.blockstv` | 2026-12-11 | `d8882ef12` | dense 88209 colors (assets/com.alexcantini.blockstv-wave283-d8882ef12.png) |
| `com.anysoftkeyboard.languagepack.indonesian` | 2026-12-11 | `d8882ef12` | dense 3990 colors (assets/com.anysoftkeyboard.languagepack.indonesian-wave283-d8882ef12.png) |
| `org.schabi.newpipe.localserver` | 2026-12-11 | `d8882ef12` | dense 1151 colors (assets/org.schabi.newpipe.localserver-wave283-d8882ef12.png) |
| `com.destructo.botox` | 2026-12-11 | `cd62c9e81` | dense 2101 colors (assets/com.destructo.botox-wave284-cd62c9e81.png) |
| `com.ghstudios.android.mhgendatabase` | 2026-12-11 | `cd62c9e81` | dense 1737 colors (assets/com.ghstudios.android.mhgendatabase-wave284-cd62c9e81.png) |
| `io.github.kennethchoinfosec.haven` | 2026-12-11 | `cd62c9e81` | dense 1515 colors (assets/io.github.kennethchoinfosec.haven-wave284-cd62c9e81.png) |
| `org.freemaps.datum` | 2026-12-11 | `4ce2643c6` | dense 24439 colors (assets/org.freemaps.datum-wave285-4ce2643c6.png) |
| `com.fm619.paperphoneplus` | 2026-12-11 | `4ce2643c6` | dense 8607 colors (assets/com.fm619.paperphoneplus-wave285-4ce2643c6.png) |
| `io.github.nyxar77.pulse` | 2026-12-11 | `4ce2643c6` | dense 1499 colors (assets/io.github.nyxar77.pulse-wave285-4ce2643c6.png) |
| `com.StudyDesk.app` | 2026-12-11 | `e436782fe` | dense 3473 colors (assets/com.StudyDesk.app-wave286-e436782fe.png) |
| `com.anysoftkeyboard.languagepack.norwegian` | 2026-12-11 | `e436782fe` | dense 1348 colors (assets/com.anysoftkeyboard.languagepack.norwegian-wave286-e436782fe.png) |
| `com.vulnerabbity.geoperion` | 2026-12-11 | `e436782fe` | dense 1228 colors (assets/com.vulnerabbity.geoperion-wave286-e436782fe.png) |
| `io.github.hathibelagal.mykanji` | 2026-12-11 | `3facbf2e2` | dense 5398 colors (assets/io.github.hathibelagal.mykanji-wave287-3facbf2e2.png) |
| `com.vanillify.app` | 2026-12-11 | `3facbf2e2` | dense 3012 colors (assets/com.vanillify.app-wave287-3facbf2e2.png) |
| `com.sleistikow.roamingborders` | 2026-12-11 | `3facbf2e2` | dense 1516 colors (assets/com.sleistikow.roamingborders-wave287-3facbf2e2.png) |
| `de.moooon.acrylicons` | 2026-12-11 | `550aa571a` | dense 19148 colors (assets/de.moooon.acrylicons-wave288-550aa571a.png) |
| `com.tunefriend.app` | 2026-12-11 | `550aa571a` | dense 2841 colors (assets/com.tunefriend.app-wave288-550aa571a.png) |
| `com.anysoftkeyboard.theme.classic_pc` | 2026-12-11 | `550aa571a` | dense 2784 colors (assets/com.anysoftkeyboard.theme.classic_pc-wave288-550aa571a.png) |
| `eu.veldsoft.brainstonz` | 2026-12-11 | `8cc2b14c3` | dense 8580 colors (assets/eu.veldsoft.brainstonz-wave289-8cc2b14c3.png) |
| `wtf.chihuahua.huallet` | 2026-12-11 | `8cc2b14c3` | dense 1718 colors (assets/wtf.chihuahua.huallet-wave289-8cc2b14c3.png) |
| `com.dtsykunov.pause` | 2026-12-11 | `8cc2b14c3` | dense 1457 colors (assets/com.dtsykunov.pause-wave289-8cc2b14c3.png) |
| `org.billthefarmer.melodeon` | 2026-12-11 | `130831742` | dense 19094 colors (assets/org.billthefarmer.melodeon-wave290-130831742.png) |
| `com.geauxweather.app` | 2026-12-11 | `130831742` | dense 1695 colors (assets/com.geauxweather.app-wave290-130831742.png) |
| `com.raiiware.forcestophelper` | 2026-12-11 | `130831742` | dense 1676 colors (assets/com.raiiware.forcestophelper-wave290-130831742.png) |
| `com.kingalex.kingpong` | 2026-12-11 | `e56739359` | dense 4512 colors (assets/com.kingalex.kingpong-wave291-e56739359.png) |
| `de.reimardoeffinger.quickdic` | 2026-12-11 | `e56739359` | dense 2448 colors (assets/de.reimardoeffinger.quickdic-wave291-e56739359.png) |
| `de.felixnuesse.timedsilence` | 2026-12-11 | `e56739359` | dense 1472 colors (assets/de.felixnuesse.timedsilence-wave291-e56739359.png) |
| `org.thosp.yourlocalweather` | 2026-12-11 | `dd0672eb5` | dense 1119 colors (assets/org.thosp.yourlocalweather-wave310-dd0672eb5.png) |
| `info.guardianproject.ripple` | 2026-12-11 | `dd0672eb5` | dense 999 colors (assets/info.guardianproject.ripple-wave310-dd0672eb5.png) |
| `org.secuso.privacyfriendlydame` | 2026-12-11 | `dd0672eb5` | dense 867 colors (assets/org.secuso.privacyfriendlydame-wave310-dd0672eb5.png) |
| `za.co.lukestonehm.logicaldefence` | 2026-12-11 | `dd0672eb5` | REGRESSION SUSPECT: best 215 -> 33 (assets/za.co.lukestonehm.logicaldefence-wave310-dd0672eb5-regressed.png) |
| `eu.veldsoft.svarka.odds.calculator` | 2026-12-11 | `24c4b761e` | dense 12995 colors (assets/eu.veldsoft.svarka.odds.calculator-wave311-24c4b761e.png) |
| `com.markusborg.test` | 2026-12-11 | `24c4b761e` | dense 2431 colors (assets/com.markusborg.test-wave311-24c4b761e.png) |
| `ro.bucharest.transit` | 2026-12-11 | `24c4b761e` | dense 2262 colors (assets/ro.bucharest.transit-wave311-24c4b761e.png) |
| `de.chadenas.cpudefense` | 2026-12-11 | `c60b9af9b` | dense 3749 colors (assets/de.chadenas.cpudefense-wave312-c60b9af9b.png) |
| `com.imi.smartedge.sidebar.panel` | 2026-12-11 | `c60b9af9b` | dense 2489 colors (assets/com.imi.smartedge.sidebar.panel-wave312-c60b9af9b.png) |
| `com.groce.app` | 2026-12-11 | `c60b9af9b` | dense 2431 colors (assets/com.groce.app-wave312-c60b9af9b.png) |
| `com.example.booklistingapk` | 2026-12-11 | `c60b9af9b` | REGRESSION SUSPECT: best 56457 -> 958 (assets/com.example.booklistingapk-wave312-c60b9af9b-regressed.png) |
| `net.opendsp.x4x4` | 2026-12-11 | `b36f11d08` | dense 3557 colors (assets/net.opendsp.x4x4-wave313-b36f11d08.png) |
| `org.xbmc.kore` | 2026-12-11 | `b36f11d08` | dense 2539 colors (assets/org.xbmc.kore-wave313-b36f11d08.png) |
| `ua.com.radiokot.lnaddr2invoice` | 2026-12-11 | `b36f11d08` | dense 2328 colors (assets/ua.com.radiokot.lnaddr2invoice-wave313-b36f11d08.png) |
| `de.hohnepeople.keepadb` | 2026-12-11 | `75287c902` | dense 1705 colors (assets/de.hohnepeople.keepadb-wave314-75287c902.png) |
| `com.synsound.app` | 2026-12-11 | `75287c902` | dense 1689 colors (assets/com.synsound.app-wave314-75287c902.png) |
| `org.secuso.privacyfriendlyboardgameclock` | 2026-12-11 | `75287c902` | dense 1128 colors (assets/org.secuso.privacyfriendlyboardgameclock-wave314-75287c902.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-11 | `1c386fc17` | dense 5201 colors (assets/com.kingalexgilbert.kingpost-wave315-1c386fc17.png) |
| `nl.devluuk.sleepywifi` | 2026-12-11 | `1c386fc17` | dense 3433 colors (assets/nl.devluuk.sleepywifi-wave315-1c386fc17.png) |
| `org.asafonov.blockbuster` | 2026-12-11 | `1c386fc17` | dense 3003 colors (assets/org.asafonov.blockbuster-wave315-1c386fc17.png) |
| `com.saiga.find.messagefinder` | 2026-12-11 | `84da7f1be` | dense 11202 colors (assets/com.saiga.find.messagefinder-wave316-84da7f1be.png) |
| `org.sosalerter.app` | 2026-12-11 | `84da7f1be` | dense 3006 colors (assets/org.sosalerter.app-wave316-84da7f1be.png) |
| `com.theforeveriris.simplevoicetool` | 2026-12-11 | `84da7f1be` | dense 2176 colors (assets/com.theforeveriris.simplevoicetool-wave316-84da7f1be.png) |
| `com.stoptheballs` | 2026-12-11 | `5c3efa736` | dense 10829 colors (assets/com.stoptheballs-wave317-5c3efa736.png) |
| `net.vantulder.tessel` | 2026-12-11 | `5c3efa736` | dense 1833 colors (assets/net.vantulder.tessel-wave317-5c3efa736.png) |
| `tmendes.com.analyticalbalancedroid` | 2026-12-11 | `5c3efa736` | dense 973 colors (assets/tmendes.com.analyticalbalancedroid-wave317-5c3efa736.png) |
| `com.anysoftkeyboard.languagepack.catalan` | 2026-12-11 | `3244ed56b` | dense 5759 colors (assets/com.anysoftkeyboard.languagepack.catalan-wave318-3244ed56b.png) |
| `com.tengu.sharetoclipboard` | 2026-12-11 | `3244ed56b` | dense 1765 colors (assets/com.tengu.sharetoclipboard-wave318-3244ed56b.png) |
| `com.quaap.computationaldemonology` | 2026-12-11 | `3244ed56b` | dense 1052 colors (assets/com.quaap.computationaldemonology-wave318-3244ed56b.png) |
| `com.damiengo.websiterss` | 2026-12-12 | `65225afd5` | dense 25748 colors (assets/com.damiengo.websiterss-wave319-65225afd5.png) |
| `com.wirelessalien.android.bhagavadgita` | 2026-12-12 | `65225afd5` | dense 12421 colors (assets/com.wirelessalien.android.bhagavadgita-wave319-65225afd5.png) |
| `io.github.u_20240816.trovepass` | 2026-12-12 | `65225afd5` | dense 1464 colors (assets/io.github.u_20240816.trovepass-wave319-65225afd5.png) |
| `barilyuk.mobilosignal` | 2026-12-12 | `65225afd5` | REGRESSION SUSPECT: best 2356 -> 428 (assets/barilyuk.mobilosignal-wave319-65225afd5-regressed.png) |
| `app.solyto` | 2026-12-12 | `835012cfc` | dense 4230 colors (assets/app.solyto-wave320-835012cfc.png) |
| `net.gsantner.markor` | 2026-12-12 | `835012cfc` | dense 2732 colors (assets/net.gsantner.markor-wave320-835012cfc.png) |
| `de.varengold.activeTAN` | 2026-12-12 | `835012cfc` | dense 1334 colors (assets/de.varengold.activeTAN-wave320-835012cfc.png) |
| `org.sw24softwares.starkeverben` | 2026-12-12 | `835012cfc` | REGRESSION SUSPECT: best 718 -> 279 (assets/org.sw24softwares.starkeverben-wave320-835012cfc-regressed.png) |
| `truewatcher.tower` | 2026-12-12 | `5a35fbb47` | dense 2379 colors (assets/truewatcher.tower-wave321-5a35fbb47.png) |
| `com.numguesser.tonio_rpchp.numberguesser` | 2026-12-12 | `5a35fbb47` | dense 2186 colors (assets/com.numguesser.tonio_rpchp.numberguesser-wave321-5a35fbb47.png) |
| `com.halftab.breakthrough` | 2026-12-12 | `5a35fbb47` | dense 2106 colors (assets/com.halftab.breakthrough-wave321-5a35fbb47.png) |
| `ch.joshuah.bibleverseapp` | 2026-12-12 | `5a35fbb47` | REGRESSION SUSPECT: best 786 -> 239 (assets/ch.joshuah.bibleverseapp-wave321-5a35fbb47-regressed.png) |
| `org.afrikalan.tuxmath` | 2026-12-12 | `b4eb0b3ba` | dense 50666 colors (assets/org.afrikalan.tuxmath-wave322-b4eb0b3ba.png) |
| `org.wikipedia` | 2026-12-12 | `b4eb0b3ba` | dense 38131 colors (assets/org.wikipedia-wave322-b4eb0b3ba.png) |
| `org.bitanon.studfinder` | 2026-12-12 | `b4eb0b3ba` | dense 35594 colors (assets/org.bitanon.studfinder-wave322-b4eb0b3ba.png) |
| `com.bombfork.opensecretsanta` | 2026-12-12 | `04ae7e500` | dense 2330 colors (assets/com.bombfork.opensecretsanta-wave323-04ae7e500.png) |
| `com.anysoftkeyboard.languagepack.sinhala` | 2026-12-12 | `04ae7e500` | dense 1302 colors (assets/com.anysoftkeyboard.languagepack.sinhala-wave323-04ae7e500.png) |
| `io.github.zk_haunt.twistcubee` | 2026-12-12 | `04ae7e500` | dense 1090 colors (assets/io.github.zk_haunt.twistcubee-wave323-04ae7e500.png) |
| `ca.leradar.app` | 2026-12-12 | `110683398` | dense 61237 colors (assets/ca.leradar.app-wave324-110683398.png) |
| `eu.quelltext.counting` | 2026-12-12 | `110683398` | dense 2485 colors (assets/eu.quelltext.counting-wave324-110683398.png) |
| `io.github.antonkulaga.glucowatch` | 2026-12-12 | `110683398` | dense 1422 colors (assets/io.github.antonkulaga.glucowatch-wave324-110683398.png) |
| `nl.devluuk.sleepywifi` | 2026-12-12 | `c581e07fa` | dense 3341 colors (assets/nl.devluuk.sleepywifi-wave325-c581e07fa.png) |
| `de.pritcloud.scalelauncher` | 2026-12-12 | `c581e07fa` | dense 619 colors (assets/de.pritcloud.scalelauncher-wave325-c581e07fa.png) |
| `com.kazufukurou.nanji` | 2026-12-12 | `c581e07fa` | dense 562 colors (assets/com.kazufukurou.nanji-wave325-c581e07fa.png) |
| `io.github.domi04151309.home` | 2026-12-12 | `c581e07fa` | dense 7309 colors (assets/io.github.domi04151309.home-wave326-c581e07fa.png) |
| `io.github.hathibelagal.mykanji` | 2026-12-12 | `c581e07fa` | dense 5124 colors (assets/io.github.hathibelagal.mykanji-wave326-c581e07fa.png) |
| `com.cityzen.cityzen` | 2026-12-12 | `c581e07fa` | dense 3580 colors (assets/com.cityzen.cityzen-wave326-c581e07fa.png) |
| `com.damiengo.websiterss` | 2026-12-12 | `1c5596b3a` | dense 6546 colors (assets/com.damiengo.websiterss-wave327-1c5596b3a.png) |
| `au.com.wallaceit.reddinator` | 2026-12-12 | `1c5596b3a` | dense 6193 colors (assets/au.com.wallaceit.reddinator-wave327-1c5596b3a.png) |
| `com.asdoi.gymwen` | 2026-12-12 | `1c5596b3a` | dense 4852 colors (assets/com.asdoi.gymwen-wave327-1c5596b3a.png) |
| `be.knars.netflixtoimdb` | 2026-12-12 | `1c5596b3a` | REGRESSION SUSPECT: best 22060 -> 197 (assets/be.knars.netflixtoimdb-wave327-1c5596b3a-regressed.png) |
| `com.damiengo.websiterss` | 2026-12-12 | `1c5596b3a` | REGRESSION SUSPECT: best 25748 -> 6546 (assets/com.damiengo.websiterss-wave327-1c5596b3a-regressed.png) |
| `io.github.lunchwine.spacetraderclassic` | 2026-12-12 | `c692edc0a` | dense 48791 colors (assets/io.github.lunchwine.spacetraderclassic-wave328-c692edc0a.png) |
| `com.npes87184.s2tdroid.donate` | 2026-12-12 | `c692edc0a` | dense 3959 colors (assets/com.npes87184.s2tdroid.donate-wave328-c692edc0a.png) |
| `com.anysoftkeyboard.languagepack.norwegian` | 2026-12-12 | `c692edc0a` | dense 1305 colors (assets/com.anysoftkeyboard.languagepack.norwegian-wave328-c692edc0a.png) |
| `com.groce.app` | 2026-12-12 | `c692edc0a` | REGRESSION SUSPECT: best 2431 -> 246 (assets/com.groce.app-wave328-c692edc0a-regressed.png) |
| `com.fm619.paperphoneplus` | 2026-12-12 | `fed8ee75d` | dense 8560 colors (assets/com.fm619.paperphoneplus-wave329-fed8ee75d.png) |
| `org.strawberryforum.argentum` | 2026-12-12 | `fed8ee75d` | dense 6459 colors (assets/org.strawberryforum.argentum-wave329-fed8ee75d.png) |
| `com.asdoi.gymwen` | 2026-12-12 | `fed8ee75d` | dense 4852 colors (assets/com.asdoi.gymwen-wave329-fed8ee75d.png) |
| `one.zagura.IonLauncher` | 2026-12-12 | `fed8ee75d` | REGRESSION SUSPECT: best 370 -> 103 (assets/one.zagura.IonLauncher-wave329-fed8ee75d-regressed.png) |
| `org.stendhalgame.client` | 2026-12-12 | `fed8ee75d` | REGRESSION SUSPECT: best 53010 -> 105 (assets/org.stendhalgame.client-wave329-fed8ee75d-regressed.png) |
| `dev.atajan.lingva_android` | 2026-12-12 | `fed8ee75d` | REGRESSION SUSPECT: best 1564 -> 478 (assets/dev.atajan.lingva_android-wave329-fed8ee75d-regressed.png) |
| `eu.veldsoft.fish.rings` | 2026-12-12 | `5fdce83dc` | dense 5914 colors (assets/eu.veldsoft.fish.rings-wave331-5fdce83dc.png) |
| `crypto.o0o0o0o0o.games.blackjack` | 2026-12-12 | `5fdce83dc` | dense 1122 colors (assets/crypto.o0o0o0o0o.games.blackjack-wave331-5fdce83dc.png) |
| `com.anysoftkeyboard.languagepack.german` | 2026-12-12 | `5fdce83dc` | dense 939 colors (assets/com.anysoftkeyboard.languagepack.german-wave331-5fdce83dc.png) |
| `com.jakubhlavacek.gtfsrealtimemap` | 2026-12-12 | `51c4f26ac` | dense 1816 colors (assets/com.jakubhlavacek.gtfsrealtimemap-wave332-51c4f26ac.png) |
| `ch.cryptobit.letterbox` | 2026-12-12 | `51c4f26ac` | dense 1570 colors (assets/ch.cryptobit.letterbox-wave332-51c4f26ac.png) |
| `com.bobek.compass` | 2026-12-12 | `51c4f26ac` | dense 710 colors (assets/com.bobek.compass-wave332-51c4f26ac.png) |
| `com.smorgasbork.hotdeath` | 2026-12-12 | `cf568d4e3` | dense 1974 colors (assets/com.smorgasbork.hotdeath-wave333-cf568d4e3.png) |
| `de.varengold.activeTAN` | 2026-12-12 | `cf568d4e3` | dense 1379 colors (assets/de.varengold.activeTAN-wave333-cf568d4e3.png) |
| `io.github.codeg0blin.videowallpaper` | 2026-12-12 | `cf568d4e3` | dense 1038 colors (assets/io.github.codeg0blin.videowallpaper-wave333-cf568d4e3.png) |
| `cz.kyblsoft.meshcore.signaltester` | 2026-12-12 | `76908bf40` | dense 3179 colors (assets/cz.kyblsoft.meshcore.signaltester-wave334-76908bf40.png) |
| `com.raiiware.forcestophelper` | 2026-12-12 | `76908bf40` | dense 1676 colors (assets/com.raiiware.forcestophelper-wave334-76908bf40.png) |
| `eu.veldsoft.complica4` | 2026-12-12 | `76908bf40` | dense 1177 colors (assets/eu.veldsoft.complica4-wave334-76908bf40.png) |
| `org.schabi.newpipe` | 2026-12-12 | `d500fb9ad` | dense 17122 colors (assets/org.schabi.newpipe-wave335-d500fb9ad.png) |
| `de.reimardoeffinger.quickdic` | 2026-12-12 | `d500fb9ad` | dense 2448 colors (assets/de.reimardoeffinger.quickdic-wave335-d500fb9ad.png) |
| `ua.com.radiokot.lnaddr2invoice` | 2026-12-12 | `d500fb9ad` | dense 2211 colors (assets/ua.com.radiokot.lnaddr2invoice-wave335-d500fb9ad.png) |
| `de.z11.roboyard` | 2026-12-12 | `d500fb9ad` | REGRESSION SUSPECT: best 1064 -> 228 (assets/de.z11.roboyard-wave335-d500fb9ad-regressed.png) |
| `com.vulnerabbity.geoperion` | 2026-12-12 | `ddde4a9e8` | dense 1646 colors (assets/com.vulnerabbity.geoperion-wave336-ddde4a9e8.png) |
| `com.oF2pks.jquarks` | 2026-12-12 | `ddde4a9e8` | dense 1538 colors (assets/com.oF2pks.jquarks-wave336-ddde4a9e8.png) |
| `de.wuapps.moredays` | 2026-12-12 | `ddde4a9e8` | dense 1341 colors (assets/de.wuapps.moredays-wave336-ddde4a9e8.png) |
| `com.wirelessalien.android.bhagavadgita` | 2026-12-12 | `16c65860c` | dense 12447 colors (assets/com.wirelessalien.android.bhagavadgita-wave337-16c65860c.png) |
| `de.HS_Aalen.don` | 2026-12-12 | `16c65860c` | dense 12305 colors (assets/de.HS_Aalen.don-wave337-16c65860c.png) |
| `io.github.ukpratik.lanternsudoku` | 2026-12-12 | `16c65860c` | dense 1402 colors (assets/io.github.ukpratik.lanternsudoku-wave337-16c65860c.png) |
| `eu.veldsoft.tuty.fruty.slot` | 2026-12-12 | `f93bdb7a6` | dense 25752 colors (assets/eu.veldsoft.tuty.fruty.slot-wave338-f93bdb7a6.png) |
| `net.opendsp.x4x4` | 2026-12-12 | `f93bdb7a6` | dense 3465 colors (assets/net.opendsp.x4x4-wave338-f93bdb7a6.png) |
| `org.billthefarmer.buses` | 2026-12-12 | `f93bdb7a6` | dense 2460 colors (assets/org.billthefarmer.buses-wave338-f93bdb7a6.png) |
| `org.schabi.newpipe` | 2026-12-12 | `bbe8be283` | dense 18635 colors (assets/org.schabi.newpipe-wave339-bbe8be283.png) |
| `org.malinux.lectureFrancais.actLecture` | 2026-12-12 | `bbe8be283` | dense 4888 colors (assets/org.malinux.lectureFrancais.actLecture-wave339-bbe8be283.png) |
| `au.com.wallaceit.reddinator` | 2026-12-12 | `bbe8be283` | dense 2770 colors (assets/au.com.wallaceit.reddinator-wave339-bbe8be283.png) |
| `au.com.wallaceit.reddinator` | 2026-12-12 | `bbe8be283` | REGRESSION SUSPECT: best 9254 -> 2770 (assets/au.com.wallaceit.reddinator-wave339-bbe8be283-regressed.png) |
| `net.xtlive.EDL.Dashboard` | 2026-12-12 | `bbe8be283` | REGRESSION SUSPECT: best 1459 -> 265 (assets/net.xtlive.EDL.Dashboard-wave339-bbe8be283-regressed.png) |
| `art.tessell.editor` | 2026-12-12 | `d95545335` | dense 1898 colors (assets/art.tessell.editor-wave340-d95545335.png) |
| `com.k2040.geojoystick` | 2026-12-12 | `d95545335` | dense 1878 colors (assets/com.k2040.geojoystick-wave340-d95545335.png) |
| `org.secuso.privacyfriendlydame` | 2026-12-12 | `d95545335` | dense 1028 colors (assets/org.secuso.privacyfriendlydame-wave340-d95545335.png) |
| `com.kingalex.kingpong` | 2026-12-12 | `6bbc6341b` | dense 4511 colors (assets/com.kingalex.kingpong-wave341-6bbc6341b.png) |
| `com.rabbitcompany.passky` | 2026-12-12 | `6bbc6341b` | dense 1576 colors (assets/com.rabbitcompany.passky-wave341-6bbc6341b.png) |
| `org.mhatta.rakkyo` | 2026-12-12 | `6bbc6341b` | dense 1500 colors (assets/org.mhatta.rakkyo-wave341-6bbc6341b.png) |
| `org.strawberryforum.argentum` | 2026-12-12 | `1b4111cd0` | dense 6493 colors (assets/org.strawberryforum.argentum-wave342-1b4111cd0.png) |
| `app.rapidsplit` | 2026-12-12 | `1b4111cd0` | dense 2816 colors (assets/app.rapidsplit-wave342-1b4111cd0.png) |
| `com.anysoftkeyboard.theme.three_d` | 2026-12-12 | `1b4111cd0` | dense 2307 colors (assets/com.anysoftkeyboard.theme.three_d-wave342-1b4111cd0.png) |
| `app.vger.voyager` | 2026-12-12 | `aee8be984` | dense 64588 colors (assets/app.vger.voyager-wave343-aee8be984.png) |
| `eu.veldsoft.tuty.fruty.slot` | 2026-12-12 | `aee8be984` | dense 25800 colors (assets/eu.veldsoft.tuty.fruty.slot-wave343-aee8be984.png) |
| `com.anysoftkeyboard.languagepack.sinhala` | 2026-12-12 | `aee8be984` | dense 1302 colors (assets/com.anysoftkeyboard.languagepack.sinhala-wave343-aee8be984.png) |
| `com.arslan.shizuwall` | 2026-12-12 | `869d5db09` | dense 1387 colors (assets/com.arslan.shizuwall-wave344-869d5db09.png) |
| `com.qralarm.app` | 2026-12-12 | `869d5db09` | dense 1095 colors (assets/com.qralarm.app-wave344-869d5db09.png) |
| `eu.woshicado.circletoshare` | 2026-12-12 | `869d5db09` | dense 994 colors (assets/eu.woshicado.circletoshare-wave344-869d5db09.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-12 | `d13bb0d80` | dense 5201 colors (assets/com.kingalexgilbert.kingpost-wave345-d13bb0d80.png) |
| `com.synsound.app` | 2026-12-12 | `d13bb0d80` | dense 1806 colors (assets/com.synsound.app-wave345-d13bb0d80.png) |
| `com.rosan.dhizuku` | 2026-12-12 | `d13bb0d80` | dense 1307 colors (assets/com.rosan.dhizuku-wave345-d13bb0d80.png) |
| `org.schabi.newpipe` | 2026-12-12 | `ae51e856a` | dense 19840 colors (assets/org.schabi.newpipe-wave346-ae51e856a.png) |
| `io.github.hathibelagal.mykanji` | 2026-12-12 | `ae51e856a` | dense 5681 colors (assets/io.github.hathibelagal.mykanji-wave346-ae51e856a.png) |
| `com.alaskalinuxuser.rilcontrol` | 2026-12-12 | `ae51e856a` | dense 1854 colors (assets/com.alaskalinuxuser.rilcontrol-wave346-ae51e856a.png) |
| `barilyuk.mobilosignal` | 2026-12-12 | `ae51e856a` | REGRESSION SUSPECT: best 2356 -> 428 (assets/barilyuk.mobilosignal-wave346-ae51e856a-regressed.png) |
| `org.baitmooth.snow` | 2026-12-12 | `75280da07` | dense 18290 colors (assets/org.baitmooth.snow-wave347-75280da07.png) |
| `com.github.trivialloop.scorehub` | 2026-12-12 | `75280da07` | dense 17987 colors (assets/com.github.trivialloop.scorehub-wave347-75280da07.png) |
| `eu.veldsoft.svarka.odds.calculator` | 2026-12-12 | `75280da07` | dense 13035 colors (assets/eu.veldsoft.svarka.odds.calculator-wave347-75280da07.png) |
| `io.github.rinoprogram.audiovisualizer` | 2026-12-12 | `d5b4aeb15` | dense 4422 colors (assets/io.github.rinoprogram.audiovisualizer-wave348-d5b4aeb15.png) |
| `com.uli.bokyfivavahana2` | 2026-12-12 | `d5b4aeb15` | dense 1359 colors (assets/com.uli.bokyfivavahana2-wave348-d5b4aeb15.png) |
| `com.anysoftkeyboard.languagepack.persian` | 2026-12-12 | `d5b4aeb15` | dense 1349 colors (assets/com.anysoftkeyboard.languagepack.persian-wave348-d5b4aeb15.png) |
| `org.billthefarmer.buses` | 2026-12-12 | `5b821822b` | dense 2460 colors (assets/org.billthefarmer.buses-wave349-5b821822b.png) |
| `org.herrlado.ask.languagepack.slovak` | 2026-12-12 | `5b821822b` | dense 1343 colors (assets/org.herrlado.ask.languagepack.slovak-wave349-5b821822b.png) |
| `biz.binarysolutions.vatcalculator` | 2026-12-12 | `5b821822b` | dense 1024 colors (assets/biz.binarysolutions.vatcalculator-wave349-5b821822b.png) |
| `de.moooon.acrylicons` | 2026-12-12 | `95313c4c8` | dense 19148 colors (assets/de.moooon.acrylicons-wave350-95313c4c8.png) |
| `net.stargw.fok` | 2026-12-12 | `95313c4c8` | dense 2010 colors (assets/net.stargw.fok-wave350-95313c4c8.png) |
| `com.beemdevelopment.aegis` | 2026-12-12 | `95313c4c8` | dense 1534 colors (assets/com.beemdevelopment.aegis-wave350-95313c4c8.png) |
| `eu.quelltext.memory` | 2026-12-12 | `82fb33b82` | dense 7402 colors (assets/eu.quelltext.memory-wave351-82fb33b82.png) |
| `com.arslan.shizuwall` | 2026-12-12 | `82fb33b82` | dense 1387 colors (assets/com.arslan.shizuwall-wave351-82fb33b82.png) |
| `com.DartChecker` | 2026-12-12 | `82fb33b82` | dense 1212 colors (assets/com.DartChecker-wave351-82fb33b82.png) |
| `eu.veldsoft.hungarian.rings` | 2026-12-12 | `e86ad8fd9` | dense 5406 colors (assets/eu.veldsoft.hungarian.rings-wave352-e86ad8fd9.png) |
| `com.tunefriend.app` | 2026-12-12 | `e86ad8fd9` | dense 2841 colors (assets/com.tunefriend.app-wave352-e86ad8fd9.png) |
| `ro.bucharest.transit` | 2026-12-12 | `e86ad8fd9` | dense 2264 colors (assets/ro.bucharest.transit-wave352-e86ad8fd9.png) |
| `eu.veldsoft.hungarian.rings` | 2026-12-12 | `c9fd06cb9` | dense 5406 colors (assets/eu.veldsoft.hungarian.rings-wave353-c9fd06cb9.png) |
| `com.otpextractor.secureotp` | 2026-12-12 | `c9fd06cb9` | dense 2036 colors (assets/com.otpextractor.secureotp-wave353-c9fd06cb9.png) |
| `org.darknetcrawler.mobile` | 2026-12-12 | `c9fd06cb9` | dense 1567 colors (assets/org.darknetcrawler.mobile-wave353-c9fd06cb9.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-12 | `e2f37ba00` | dense 42802 colors (assets/io.github.jens_3.socialdeductiongame-wave354-e2f37ba00.png) |
| `net.ebt.muzei.miyazaki` | 2026-12-12 | `e2f37ba00` | dense 1806 colors (assets/net.ebt.muzei.miyazaki-wave354-e2f37ba00.png) |
| `io.github.zk_haunt.twistcubee` | 2026-12-12 | `e2f37ba00` | dense 1179 colors (assets/io.github.zk_haunt.twistcubee-wave354-e2f37ba00.png) |
| `io.github.digitalvalut.logos` | 2026-12-12 | `518813aa9` | dense 16785 colors (assets/io.github.digitalvalut.logos-wave355-518813aa9.png) |
| `nl.devluuk.sleepywifi` | 2026-12-12 | `518813aa9` | dense 3433 colors (assets/nl.devluuk.sleepywifi-wave355-518813aa9.png) |
| `com.ghstudios.android.mhgendatabase` | 2026-12-12 | `518813aa9` | dense 1737 colors (assets/com.ghstudios.android.mhgendatabase-wave355-518813aa9.png) |
| `com.prhlt.aemus.Read4SpeechExperiments` | 2026-12-12 | `518813aa9` | REGRESSION SUSPECT: best 1161 -> 342 (assets/com.prhlt.aemus.Read4SpeechExperiments-wave355-518813aa9-regressed.png) |
| `com.voyagerfiles` | 2026-12-12 | `bde14e3d7` | dense 1547 colors (assets/com.voyagerfiles-wave356-bde14e3d7.png) |
| `com.anysoftkeyboard.languagepack.greek` | 2026-12-12 | `bde14e3d7` | dense 1343 colors (assets/com.anysoftkeyboard.languagepack.greek-wave356-bde14e3d7.png) |
| `de.kaffeemitkoffein.tinyweatherforecastgermany` | 2026-12-12 | `bde14e3d7` | dense 942 colors (assets/de.kaffeemitkoffein.tinyweatherforecastgermany-wave356-bde14e3d7.png) |
| `org.stendhalgame.client` | 2026-12-12 | `bde14e3d7` | REGRESSION SUSPECT: best 53010 -> 205 (assets/org.stendhalgame.client-wave356-bde14e3d7-regressed.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-12 | `fd8602867` | dense 42955 colors (assets/io.github.jens_3.socialdeductiongame-wave357-fd8602867.png) |
| `com.anysoftkeyboard.theme.israel64` | 2026-12-12 | `fd8602867` | dense 10744 colors (assets/com.anysoftkeyboard.theme.israel64-wave357-fd8602867.png) |
| `com.alaskalinuxuser.justchess` | 2026-12-12 | `fd8602867` | dense 2702 colors (assets/com.alaskalinuxuser.justchess-wave357-fd8602867.png) |
| `org.schabi.newpipe` | 2026-12-12 | `d0993e74c` | dense 23826 colors (assets/org.schabi.newpipe-wave358-d0993e74c.png) |
| `de.reimardoeffinger.quickdic` | 2026-12-12 | `d0993e74c` | dense 2352 colors (assets/de.reimardoeffinger.quickdic-wave358-d0993e74c.png) |
| `org.mhatta.rakkyo` | 2026-12-12 | `d0993e74c` | dense 1526 colors (assets/org.mhatta.rakkyo-wave358-d0993e74c.png) |
| `barilyuk.mobilosignal` | 2026-12-12 | `d0993e74c` | REGRESSION SUSPECT: best 2356 -> 428 (assets/barilyuk.mobilosignal-wave358-d0993e74c-regressed.png) |
| `org.freemaps.datum` | 2026-12-12 | `6e65a6e15` | dense 24443 colors (assets/org.freemaps.datum-wave359-6e65a6e15.png) |
| `com.santiagorodriguez.countaway` | 2026-12-12 | `6e65a6e15` | dense 6897 colors (assets/com.santiagorodriguez.countaway-wave359-6e65a6e15.png) |
| `ua.com.radiokot.lnaddr2invoice` | 2026-12-12 | `6e65a6e15` | dense 2328 colors (assets/ua.com.radiokot.lnaddr2invoice-wave359-6e65a6e15.png) |
| `de.goraran.astroclock` | 2026-12-12 | `623d412e5` | dense 8989 colors (assets/de.goraran.astroclock-wave360-623d412e5.png) |
| `io.github.hathibelagal.eidetic` | 2026-12-12 | `623d412e5` | dense 940 colors (assets/io.github.hathibelagal.eidetic-wave360-623d412e5.png) |
| `com.vaudibert.canidrive` | 2026-12-12 | `623d412e5` | dense 897 colors (assets/com.vaudibert.canidrive-wave360-623d412e5.png) |
| `io.github.dorumrr.de1984` | 2026-12-12 | `623d412e5` | REGRESSION SUSPECT: best 4792 -> 689 (assets/io.github.dorumrr.de1984-wave360-623d412e5-regressed.png) |
| `de.varengold.activeTAN` | 2026-12-12 | `fbfef0190` | dense 1334 colors (assets/de.varengold.activeTAN-wave361-fbfef0190.png) |
| `eu.domob.shopt2` | 2026-12-12 | `fbfef0190` | dense 970 colors (assets/eu.domob.shopt2-wave361-fbfef0190.png) |
| `org.billthefarmer.print` | 2026-12-12 | `fbfef0190` | dense 858 colors (assets/org.billthefarmer.print-wave361-fbfef0190.png) |
| `com.quaap.dodatheexploda` | 2026-12-12 | `5694181f4` | dense 4137 colors (assets/com.quaap.dodatheexploda-wave362-5694181f4.png) |
| `tranquvis.simplesmsremote` | 2026-12-12 | `5694181f4` | dense 878 colors (assets/tranquvis.simplesmsremote-wave362-5694181f4.png) |
| `me.hackerchick.sharetoinputstick` | 2026-12-12 | `5694181f4` | dense 646 colors (assets/me.hackerchick.sharetoinputstick-wave362-5694181f4.png) |
| `at.h4x.awhip` | 2026-12-12 | `5694181f4` | REGRESSION SUSPECT: best 3356 -> 276 (assets/at.h4x.awhip-wave362-5694181f4-regressed.png) |
| `net.gsantner.markor` | 2026-12-12 | `ad476c5f8` | dense 2766 colors (assets/net.gsantner.markor-wave363-ad476c5f8.png) |
| `org.fossify.filemanager` | 2026-12-12 | `ad476c5f8` | dense 754 colors (assets/org.fossify.filemanager-wave363-ad476c5f8.png) |
| `org.nuclearfog.smither` | 2026-12-12 | `ad476c5f8` | dense 635 colors (assets/org.nuclearfog.smither-wave363-ad476c5f8.png) |
| `net.gitsaibot.af` | 2026-12-12 | `ad476c5f8` | REGRESSION SUSPECT: best 6139 -> 206 (assets/net.gitsaibot.af-wave363-ad476c5f8-regressed.png) |
| `dk.dustytales.sixshooter` | 2026-12-12 | `403efc435` | dense 18601 colors (assets/dk.dustytales.sixshooter-wave364-403efc435.png) |
| `io.kuenzler.whatsappwebtogo` | 2026-12-12 | `403efc435` | dense 5331 colors (assets/io.kuenzler.whatsappwebtogo-wave364-403efc435.png) |
| `org.fossify.gallery` | 2026-12-12 | `403efc435` | dense 4905 colors (assets/org.fossify.gallery-wave364-403efc435.png) |
| `at.h4x.awhip` | 2026-12-12 | `0bc6def53` | dense 3343 colors (assets/at.h4x.awhip-wave365-0bc6def53.png) |
| `com.meshkachoutility` | 2026-12-12 | `0bc6def53` | dense 1854 colors (assets/com.meshkachoutility-wave365-0bc6def53.png) |
| `com.tengu.sharetoclipboard` | 2026-12-12 | `0bc6def53` | dense 1773 colors (assets/com.tengu.sharetoclipboard-wave365-0bc6def53.png) |
| `com.anysoftkeyboard.theme.classic_pc` | 2026-12-12 | `baa88de7a` | dense 2720 colors (assets/com.anysoftkeyboard.theme.classic_pc-wave366-baa88de7a.png) |
| `dev.develsinthedetails.eatpoopyoucat` | 2026-12-12 | `baa88de7a` | dense 1305 colors (assets/dev.develsinthedetails.eatpoopyoucat-wave366-baa88de7a.png) |
| `de.schliweb.sambalite` | 2026-12-12 | `baa88de7a` | dense 1177 colors (assets/de.schliweb.sambalite-wave366-baa88de7a.png) |
| `com.github.niccokunzmann.hanumanchalisa` | 2026-12-12 | `9efe6eb84` | dense 179063 colors (assets/com.github.niccokunzmann.hanumanchalisa-wave367-9efe6eb84.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-12 | `9efe6eb84` | dense 5083 colors (assets/com.kingalexgilbert.kingpost-wave367-9efe6eb84.png) |
| `eu.siacs.conversations` | 2026-12-12 | `9efe6eb84` | dense 1894 colors (assets/eu.siacs.conversations-wave367-9efe6eb84.png) |
| `com.tomer.poke.notifier` | 2026-12-12 | `941400c33` | dense 691 colors (assets/com.tomer.poke.notifier-wave368-941400c33.png) |
| `io.github.jens_3.socialdeductiongame` | 2026-12-12 | `29d021ef8` | dense 42955 colors (assets/io.github.jens_3.socialdeductiongame-wave369-29d021ef8.png) |
| `com.noirgym.app` | 2026-12-12 | `29d021ef8` | dense 18535 colors (assets/com.noirgym.app-wave369-29d021ef8.png) |
| `eu.quelltext.counting` | 2026-12-12 | `29d021ef8` | dense 2525 colors (assets/eu.quelltext.counting-wave369-29d021ef8.png) |
| `us.spotco.maps` | 2026-12-12 | `c26ea2624` | dense 13468 colors (assets/us.spotco.maps-wave370-c26ea2624.png) |
| `com.iceout.app` | 2026-12-12 | `c26ea2624` | dense 1962 colors (assets/com.iceout.app-wave370-c26ea2624.png) |
| `one.scarecrow.games.OPMT` | 2026-12-12 | `c26ea2624` | dense 1028 colors (assets/one.scarecrow.games.OPMT-wave370-c26ea2624.png) |
| `com.noirgym.app` | 2026-12-12 | `33bde61eb` | dense 18648 colors (assets/com.noirgym.app-wave371-33bde61eb.png) |
| `io.github.choganhq.chogan` | 2026-12-12 | `33bde61eb` | dense 1619 colors (assets/io.github.choganhq.chogan-wave371-33bde61eb.png) |
| `cz.jirkovsky.lukas.chmupocasi` | 2026-12-12 | `33bde61eb` | dense 1468 colors (assets/cz.jirkovsky.lukas.chmupocasi-wave371-33bde61eb.png) |
| `com.cityzen.cityzen` | 2026-12-12 | `d86392f5d` | dense 3187 colors (assets/com.cityzen.cityzen-wave372-d86392f5d.png) |
| `io.github.jeffin_v.apiflow` | 2026-12-12 | `d86392f5d` | dense 2175 colors (assets/io.github.jeffin_v.apiflow-wave372-d86392f5d.png) |
| `com.babytouchlock` | 2026-12-12 | `d86392f5d` | dense 2168 colors (assets/com.babytouchlock-wave372-d86392f5d.png) |
| `io.github.lunchwine.spacetraderclassic` | 2026-12-12 | `e30a706fb` | dense 48791 colors (assets/io.github.lunchwine.spacetraderclassic-wave373-e30a706fb.png) |
| `io.github.digitalvalut.logos` | 2026-12-12 | `e30a706fb` | dense 16785 colors (assets/io.github.digitalvalut.logos-wave373-e30a706fb.png) |
| `com.theforeveriris.simplevoicetool` | 2026-12-12 | `e30a706fb` | dense 2072 colors (assets/com.theforeveriris.simplevoicetool-wave373-e30a706fb.png) |
| `cat.pantsu.nyaapantsu` | 2026-12-12 | `8666e6cd6` | dense 6406 colors (assets/cat.pantsu.nyaapantsu-wave374-8666e6cd6.png) |
| `com.destructo.botox` | 2026-12-12 | `8666e6cd6` | dense 2101 colors (assets/com.destructo.botox-wave374-8666e6cd6.png) |
| `com.jakubhlavacek.gtfsrealtimemap` | 2026-12-12 | `8666e6cd6` | dense 1816 colors (assets/com.jakubhlavacek.gtfsrealtimemap-wave374-8666e6cd6.png) |
| `dev.steamy.bitcointicker` | 2026-12-12 | `461f27f33` | dense 1677 colors (assets/dev.steamy.bitcointicker-wave375-461f27f33.png) |
| `org.woheller69.gpscockpit` | 2026-12-12 | `461f27f33` | dense 1202 colors (assets/org.woheller69.gpscockpit-wave375-461f27f33.png) |
| `org.scid.android` | 2026-12-12 | `461f27f33` | dense 1169 colors (assets/org.scid.android-wave375-461f27f33.png) |
| `com.stoptheballs` | 2026-12-12 | `5e3a7ea5f` | dense 10829 colors (assets/com.stoptheballs-wave376-5e3a7ea5f.png) |
| `eu.veldsoft.brainstonz` | 2026-12-12 | `5e3a7ea5f` | dense 8580 colors (assets/eu.veldsoft.brainstonz-wave376-5e3a7ea5f.png) |
| `com.alaskalinuxuser.rilcontrol` | 2026-12-12 | `5e3a7ea5f` | dense 1854 colors (assets/com.alaskalinuxuser.rilcontrol-wave376-5e3a7ea5f.png) |
| `eu.veldsoft.brainstonz` | 2026-12-12 | `07017d0ae` | dense 8580 colors (assets/eu.veldsoft.brainstonz-wave377-07017d0ae.png) |
| `org.herrlado.ask.languagepack.czech` | 2026-12-12 | `07017d0ae` | dense 5182 colors (assets/org.herrlado.ask.languagepack.czech-wave377-07017d0ae.png) |
| `com.raiiware.forcestophelper` | 2026-12-12 | `07017d0ae` | dense 1672 colors (assets/com.raiiware.forcestophelper-wave377-07017d0ae.png) |
| `org.scoutant.rpn` | 2026-12-12 | `07017d0ae` | REGRESSION SUSPECT: best 570 -> 200 (assets/org.scoutant.rpn-wave377-07017d0ae-regressed.png) |
| `v4lpt.vpt.pwg` | 2026-12-12 | `1df3b7ab4` | dense 1075 colors (assets/v4lpt.vpt.pwg-wave378-1df3b7ab4.png) |
| `v4lpt.vpt.f003.gdp` | 2026-12-12 | `1df3b7ab4` | dense 1045 colors (assets/v4lpt.vpt.f003.gdp-wave378-1df3b7ab4.png) |
| `dnsfilter.android` | 2026-12-12 | `1df3b7ab4` | dense 800 colors (assets/dnsfilter.android-wave378-1df3b7ab4.png) |
| `org.afrikalan.tuxmath` | 2026-12-12 | `9a994a19e` | dense 50772 colors (assets/org.afrikalan.tuxmath-wave379-9a994a19e.png) |
| `com.hos_dvk.easyphone.full` | 2026-12-12 | `9a994a19e` | dense 25285 colors (assets/com.hos_dvk.easyphone.full-wave379-9a994a19e.png) |
| `com.appmindlab.nano` | 2026-12-12 | `9a994a19e` | dense 938 colors (assets/com.appmindlab.nano-wave379-9a994a19e.png) |
| `org.anothermonitor` | 2026-12-12 | `faa40d170` | dense 1891 colors (assets/org.anothermonitor-wave380-faa40d170.png) |
| `cc.chenhe.qqnotifyevo` | 2026-12-12 | `faa40d170` | dense 1323 colors (assets/cc.chenhe.qqnotifyevo-wave380-faa40d170.png) |
| `com.blueapps.egyptianwriter` | 2026-12-12 | `faa40d170` | dense 1076 colors (assets/com.blueapps.egyptianwriter-wave380-faa40d170.png) |
| `truewatcher.tower` | 2026-12-12 | `c62f28db7` | dense 2373 colors (assets/truewatcher.tower-wave381-c62f28db7.png) |
| `com.oF2pks.jquarks` | 2026-12-12 | `c62f28db7` | dense 1538 colors (assets/com.oF2pks.jquarks-wave381-c62f28db7.png) |
| `org.blitzortung.android.app` | 2026-12-12 | `c62f28db7` | dense 1198 colors (assets/org.blitzortung.android.app-wave381-c62f28db7.png) |
| `eu.veldsoft.vitoshadm` | 2026-12-12 | `5bbf82691` | dense 65560 colors (assets/eu.veldsoft.vitoshadm-wave382-5bbf82691.png) |
| `free.rm.skytube.legacy.oss` | 2026-12-12 | `5bbf82691` | dense 31975 colors (assets/free.rm.skytube.legacy.oss-wave382-5bbf82691.png) |
| `com.kingalexgilbert.kingpost` | 2026-12-12 | `5bbf82691` | dense 5201 colors (assets/com.kingalexgilbert.kingpost-wave382-5bbf82691.png) |
