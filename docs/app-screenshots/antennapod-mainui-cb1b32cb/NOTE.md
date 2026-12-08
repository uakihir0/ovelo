# antennapod — real main UI renders

git: cb1b32cbb58b675bac3a869ddd2b1b5891dfa5f9
date: 2026-12-08

Home/Search top bar, welcome empty state with correct copy, bottom nav
(Home/Queue/Inbox/Subscriptions/More with icons). Empty state is CORRECT
(no subscriptions). Bottom-nav taps don't switch tabs yet — coordinate/
hit investigation ongoing; tapview doesn't resolve nav labels (text is
in child views of the clickable item — known tapview limitation).
