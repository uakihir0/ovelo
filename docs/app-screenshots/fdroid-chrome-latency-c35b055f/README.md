# F-Droid chrome latency at c35b055f

NOT a regression: the same binary renders full chrome (title bar, action
icons, bottom nav Discover/Search/My apps) at t=35s but pure white at
t=13s. Cold-boot latency for F-Droid chrome is 20-35s — probes must wait
at least 35s before concluding anything. Feed content still empty
(composition leaf, parallel-owned).
