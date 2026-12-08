# org.videolan.vlc — main UI reached via onboarding skip

git: bffea7fb15bec7ac855402f8e82757bc45c97bc1
date: 2026-12-08

Onboarding (Welcome/Next/Done pager) renders fully; `tapview Skip` at
(196,600) is claimed (a1) and dismisses onboarding into the real main
interface: app bar with cone logo + search affordance, videos/Playlists
tabs, bottom navigation (Video/Audio/Browse/Playlists/More, orange
active tint), media scanner "Loading" state running. Zero uncaught
exceptions through the transition.

Remaining gaps: top bar overlap and squished tab strip are the known
measure-collapse leaf; media list stays empty because storage
permissions/media-store backend are unimplemented surface.
