# F-Droid end-to-end sync completion (commit 138ddb23)

fdroid-feed.png: the Discover feed after a full 76MB index sync completed
end-to-end on the current binary — 5103 apps in AppMetadata, lastUpdated set,
write phase finished (fdroid_db 188MB). Feed rows (New apps / Recently updated
/ Most downloaded) render with real repository content.

Root cause of the multi-week stall and its fix: docs/investigating.md cont.602 —
the universal equals content-comparison for direct List implementors caused
infinite recursion in compose snapshot reads, starving all worker coroutines.
