# colors.overflow — coordinate taps navigate and toggle

git: 0e0dc8f2df0d24a860071f35864ad6658f5dcc2d
date: 2026-12-08

KEY FINDING: coordinate taps DO work in veldsoft games — tap navigated
menu → settings screen (opponent-mode checkboxes + Back), a second tap
toggled a checkbox green. The earlier "unresponsive" reads were tapview
resolution failures: menu labels are canvas-drawn, not views, so tapview
never resolves. Input pipeline confirmed live here; residual is measure
offsets shifting rows from their visual positions.
