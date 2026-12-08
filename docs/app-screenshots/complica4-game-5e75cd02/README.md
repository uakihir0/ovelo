# complica4 (eu.veldsoft.complica4) — working

git: 5e75cd02

- splash-carousel.png: splash WebView banner.html carousel mid-rotation
  (book-cover slide) — live overlay compositing pre-transition
- game.png: post-transition GameActivity — java.util.Timer(5000ms from
  manifest meta-data) fires, startActivity chains through Class.forName
  redirect, game board renders (roleri_logo full-size background over
  black, white.png pieces). cont.730 — originally misread as a frozen
  splash; resource analysis proved correct rendering.
- Gameplay interaction unproven: classic-view hit acceptance is the
  parallel-owned leaf.
