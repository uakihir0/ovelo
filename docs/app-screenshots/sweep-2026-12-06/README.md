# App sweep — 2026-12-06 (binary `b5dcac15`)

Automated 33-second launch sweep of every app in the store (87 APKs).
Each app was screenshot-captured at ~33s after launch; verdicts in `results.txt`
(pipe-separated `package|verdict|note`). Screenshots are JPEGs named after the package.

## Totals

| verdict | count |
|---|---|
| PASS (UI renders correctly) | 58 |
| PARTIAL (renders but incomplete/broken) | 21 |
| FAIL (blank, crash, or no window) | 8 |

Verdicts are launch-time rendering only — interaction, correctness of content,
and longer-running behavior are not covered. `PARTIAL` rows name what is missing;
`FAIL-blank` rows are candidates for deeper investigation, `FAIL-crash`/`FAIL-nowindow`
rows have triage notes in the main compatibility doc.

Regression procedure: re-run the harness on a new build, diff verdicts against
`results.txt`; any PASS that regresses is a blocker. The harness itself lives in
session tooling (spawn per-app `ovelo run <pkg>`, `screencapture` at 33s) — replicate
with the same timing before comparing.
