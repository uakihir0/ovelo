# Sweep 2026-12-08 (post float-bits fix, commit 65bac538)

160-app sweep after the flt_bits broad fix (HSVToColor/matrices/interpolators).
Per-app capture sizes in results.txt (bytes of PNG; larger = more content rendered).

Distribution: 103 render (>20KB), 34 small (15-20KB), 19 tiny (<15KB), 2 no-capture.
Largest: buses 492KB (full OSM map), noirgym 377KB, melodeon 375KB, accordion 364KB,
sixshooter 296KB, torchclient 182KB.
Notable improvements vs previous sweep: aegis 0->35KB (vault UI live), game2048 tiny->small.
BLACK-SURFACE trio resolved earlier: snake (trail), balancetheball, tickerwidget rendering.
