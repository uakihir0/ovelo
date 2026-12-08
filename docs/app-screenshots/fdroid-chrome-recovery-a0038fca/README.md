# fdroid chrome recovery evidence at a0038fca

F-Droid title bar + bottom navigation (Discover/Search/My apps) rendering
again after parallel composition fixes (main through 36df356c). Feed
content still not verified — a native file-picker dialog that fdroid
triggers at startup occludes the window and interferes with probing.
NOTE: the picker itself is an environment hazard corrupting probes —
appears whenever fdroid runs, reappears after cancel.
