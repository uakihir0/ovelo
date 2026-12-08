# org.secuso.privacyfriendlyludo — onboarding skip + menu interactive

git: 4fc0b86c42f6fd56d0bd29e71834159800f72de1
date: 2026-12-08

tapview Skip (claimed a1) dismisses onboarding into the main menu:
ludo board preview with colored corner pieces, player-count carousel,
own-dice checkbox, New game/Continue buttons all render in theme blue.
tapview "New game" claimed a1 and flipped the title arrow — fragment
transition fires. Board tiles onboarding buttons at the very bottom sit
clipped — measure-collapse leaf family.
