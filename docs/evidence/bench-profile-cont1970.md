# Minimal bench profile (cont.1970)

## Profile definition (Cargo.toml)

    [profile.bench]
    inherits = "dev"
    strip = "symbols"

## Rationale

- `[profile.dev]` in this workspace already builds at `opt-level = 2`,
  so dev-profile microbench numbers are meaningful throughput signals,
  not debug-build noise. The bench profile inherits that and adds
  symbol stripping for smaller artifacts.
- The full `[profile.release]` run stays disk-gated: the release dep
  compile empirically aborts at 116Mi free during early dependency
  compilation on this 96%-full APFS volume (cont.1967). Exact
  requirement to ungate: repo-external disk pressure relief yielding
  ~1.2GB free (the machine's volume is full from data outside the
  repo; no repo-artifact cleanup closes the gap).

## Numbers (this machine, 2026-12-13)

| bench | dev (opt-level 2) | historical release baseline |
|---|---|---|
| trivial static dispatch | 378 ns/frame, 1.0 allocs/frame | 251-270 ns/frame (cont.833 era) |
| instantiate (no-arg) | 3.00 allocs/call | — |
| sweep_popup_frames settled / flooded | 2 ns / 790 ns, 0.00 / 6.00 allocs | — |

Caveat: dev opt-level 2 vs release opt-level 3 accounts for part of
the 378 vs 251-270 gap; the counting allocator (test builds only)
adds one relaxed atomic per allocation pair. The release re-measurement
under the full profile remains the disk-gated follow-up.

## Empirical run attempt (2026-12-13)

`cargo test --profile bench` was attempted and killed within seconds:
a custom named profile compiles every dependency into a SEPARATE
target directory additively (target/bench alongside target/debug),
consuming ~500Mi before the first crate finished — disk fell to
223Mi and the artifacts were removed. Conclusion: on THIS machine
the meaningful benchmark path is the dev profile itself (already
opt-level 2 — its numbers ARE the minimal-bench numbers); the
committed [profile.bench] definition serves machines with headroom
and documents the intended configuration. Exact ungate requirement
for any non-dev profile: repo-external relief yielding ~2GB free.
