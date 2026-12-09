# Quantified fidelity table — coverage_ratio across compared apps

Generated 2026-12-09 from census-wave captures vs F-Droid reference screenshots.
coverage_ratio = cap_coverage / ref_coverage — the fraction of non-background grid
cells in each image. 1.0 means equal structural density. Caveats: state differences
(onboarding vs post-setup, empty vs populated content) shift the ratio in BOTH
directions — ratios >1 can mean duplication defects OR richer runtime state;
ratios <1 can mean missing content OR emptier runtime state. Human review of the
side-by-side comparisons in docs/app-screenshots/assets/ stays part of the pipeline.
Method: tools/truth_compare.py (content_diff + coverage metrics), cont.978.

```
 ratio pkg                                           cdiff refcov capcov  refcol  capcol
  0.31 org.videomator                                0.164  0.742  0.233   54583     112
  0.35 io.github.buildsbyben.shoppinglistcalc        0.150  0.891  0.314    2223     630
  0.36 com.nathaniel.motus.cavevin                   0.150  0.803  0.289   13227     239
  0.38 com.anysoftkeyboard.languagepack.hebrew       0.300  0.958  0.364    9425     222
  0.39 com.anysoftkeyboard.languagepack.kurdish      0.400  0.927  0.361    1020     229
  0.40 com.geekorum.ttrss.free                       0.405  0.840  0.336   26771     289
  0.42 com.antony.muzei.pixiv                        0.365  0.821  0.342   81772     409
  0.42 me.testcase.ognarviewer                       0.416  0.797  0.334   41509     134
  0.44 org.videolan.vlc                              0.386  0.768  0.340  216943     912
  0.48 com.tughi.aggregator                          0.187  0.580  0.279    1724     210
  0.51 io.github.friesi23.mhabit                     0.291  0.654  0.334    5964     107
  0.51 de.moroway.oc                                 0.447  0.676  0.346   48212     127
  0.53 com.anysoftkeyboard.languagepack.pilaga       0.634  0.910  0.480     858     253
  0.53 org.nhcham.hamfisted                          0.309  0.633  0.335    8236     106
  0.53 com.example.regis_cat                         0.763  0.462  0.247   46991     116
  0.57 com.lukeneedham.vibrator                      0.461  0.581  0.334    1215     107
  0.59 com.polar.nextcloudservices                   0.217  0.843  0.501    4777     417
  0.61 com.subtitlescreen                            0.537  0.802  0.492   77314     645
  0.65 com.github.cvzi.screenshottile                0.364  0.905  0.584    4858     424
  0.65 com.vonglasow.michael.qz                      0.171  0.432  0.279    1420     167
  0.69 org.secuso.privacyfriendlyboardgameclock      0.368  0.849  0.587    3945     608
  0.69 com.vladrip.drgassistant                      0.452  0.749  0.520    8786     207
  0.71 com.asdoi.timetable                           0.375  0.571  0.406    2530     303
  0.74 org.decsync.flym                              0.210  0.552  0.410   16749     512
  0.76 cn.ac.lz233.tarnhelm                          0.462  0.841  0.635    2962    1355
  0.84 org.herrlado.ask.languagepack.czech           0.279  0.717  0.600   21805    5062
  0.88 org.asteroidos.sync                           0.665  0.364  0.320    1529     470
  0.90 io.github.v2compose                           0.407  0.374  0.335    9432     107
  0.92 de.pritcloud.appstow                          0.532  0.468  0.431    8540    1547
  0.94 com.trikset.gamepad2                          0.188  0.857  0.803  216866     574
  0.95 com.micoyc.speakthat                          0.394  0.758  0.719   17501     912
  0.96 app.fedilab.nitterizemelite                   0.151  0.753  0.721    2843     257
  0.96 com.mooneva.app                               0.332  0.438  0.420   10708    1720
  0.97 net.vantulder.tessel                          0.274  0.843  0.817    7063    1731
  0.97 de.westnordost.luftlinie                      0.737  0.951  0.924     271     256
  0.99 com.hello.randomname                          0.276  0.958  0.950     897     462
  1.00 corewala.gemini.buran                         0.256  0.879  0.877     371     285
  1.04 eu.veldsoft.svarka.odds.calculator            0.184  0.495  0.513   29354   11826
  1.04 com.robertmengual.toberquizz                  0.256  0.830  0.862    2623     700
  1.07 com.pierreduchemin.smsforward                 0.223  0.917  0.977    3376     105
  1.09 com.parishod.watomatic                        0.440  0.900  0.979   18987     197
  1.09 com.rafapps.simplenotes                       0.319  0.882  0.960    1817     257
  1.10 com.DartChecker                               0.221  0.867  0.958    5708     478
  1.12 biz.binarysolutions.mindfulscale              0.304  0.538  0.605    1772     435
  1.13 com.ashkanrafiee.librecontactsbackup          0.539  0.510  0.575   21644    2272
  1.14 com.limecore.nexus                            0.171  0.281  0.320    6804     843
  1.15 in.sunilpaulmathew.ashell                     0.454  0.747  0.859    2730    1842
  1.15 com.zygisk_enc.notivault                      0.470  0.315  0.363    6060     791
  1.16 gmdice                                        0.212  0.321  0.373    4884    1158
  1.17 com.kazufukurou.nanji                         0.458  0.772  0.906   47778     513
  1.19 de.rampro.activitydiary                       0.405  0.824  0.979   54381     105
  1.19 com.github.timboode.statefulspeedometer       0.248  0.763  0.907     574     579
  1.22 it.feio.android.omninotes.foss                0.579  0.744  0.904   40145     441
  1.22 com.quaap.fishberserker                       0.461  0.759  0.927   45817     255
  1.23 me.lucky.sentry                               0.207  0.792  0.971    2037     140
  1.23 net.ibbaa.keepitup                            0.235  0.795  0.976    1564     363
  1.24 net.tlfoxhuman.droidstress                    0.393  0.359  0.444    1150     227
  1.26 ch.cryptobit.letterbox                        0.466  0.415  0.524    6128    1387
  1.27 ac.stresa.uturn                               0.886  0.774  0.982    4634     370
  1.29 com.terokarvinen.x54ask                       0.465  0.315  0.406    1805     129
  1.29 com.kolloware.hypezigapp                      0.403  0.340  0.439    4277     918
  1.30 com.rosan.dhizuku                             0.450  0.258  0.336    3596     133
  1.36 com.arduia.expense                            0.673  0.719  0.980    2653     125
  1.36 com.gnzalobnites.dailywallpapers              0.441  0.716  0.977  187441     105
  1.39 app.murinelauncher                            0.457  0.704  0.979   70099     105
  1.49 com.signalsense.app                           0.167  0.325  0.484   13193    1618
  1.50 com.clicc                                     0.264  0.216  0.325    1124     322
  1.51 io.github.installalogs                        0.442  0.293  0.441    6021     270
  1.52 com.yacgroup.yacguide                         0.306  0.620  0.940    3136     220
  1.58 org.darknetcrawler.mobile                     0.127  0.323  0.509   36404    1567
  1.60 it.danieleverducci.lunatracker                0.152  0.398  0.635    6917     475
  1.60 org.connectbot                                0.763  0.172  0.276    5401     116
  1.87 app.simple.felicity                           0.394  0.525  0.980   45251     105
  1.95 org.andstatus.app                             0.257  0.513  0.998   12470     115
  1.96 it.livetempo.app                              0.137  0.340  0.666    1249     660
  1.96 com.gasperpintar.smokingtracker               0.261  0.498  0.977     256     105
  2.21 in.digistorm.aksharam                         0.278  0.443  0.979    3462     105
  2.43 org.tengel.planisphere                        0.398  0.207  0.504   14967     795
  3.13 com.tortel.syslog                             0.434  0.167  0.523    2541     633
  3.27 fr.ralala.hexviewer                           0.632  0.291  0.953     255     222
  3.33 org.zephyrsoft.sdbviewer                      0.570  0.104  0.346    1126     491
  4.50 countforme                                    0.233  0.104  0.468    7590    1282
  4.97 com.github.muellerma.nfcreader                0.189  0.189  0.939    2415     387
  5.07 com.dosse.speedtest                           0.301  0.072  0.365    1608     548
  5.11 io.rebble.charon                              0.368  0.090  0.460     799     363
total compared: 85
```
