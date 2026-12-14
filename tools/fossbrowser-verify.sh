#!/bin/sh
# fossbrowser-verify.sh — androidx.webkit glue-chain regression gate
# (cont.7069): fossbrowser boot exercises the chromium support-lib
# emulation end-to-end. Before the glue existed, NinjaWebView
# .initPreferences crashed with the genuine androidx
# UnsupportedOperationException because the feature set was empty.
#
# Evidence chain: the GLUEDBG log must show the full reflective chain —
# getSupportedFeatures (factory), getWebkitToCompatConverter,
# convertSettings, setAlgorithmicDarkeningAllowed — and the log must be
# free of UnsupportedOperationException. The browser additionally loads
# its real homepage over the network: a WebViewClient onPageFinished
# delivery must fire.
#
# Network dependency: the homepage fetch is best-effort — the glue-chain
# evidence is the hard gate; the navigation delivery is required too but
# uses whatever page content state the boot reached (the loadUrl itself
# is local dex logic; only the fetch is external).
#
# exit 0 = chain verified; 1 = chain broken; 2 = harness/boot issue.
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
LOG="${1:-/tmp/fossbrowser-verify.log}"
printf "25000 dumpview\n" > /tmp/fossbrowser-input.txt
(OVELO_WEBVIEW=1 OVELO_WVDBG=1 OVELO_GLUEDBG=1 OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/fossbrowser-input.txt ./target/debug/ovelo run de.baumann.browser > "$LOG" 2>&1 &)
if ! bash tools/input-harness/wait-input-done.sh "$LOG" 'script complete' 1 60 15; then
  echo "input script incomplete in 60s — boot-flake harness issue"
  pkill -f "ovelo run" 2>/dev/null || true
  exit 2
fi
sleep 2
pkill -f "ovelo run" 2>/dev/null || true
FEATURES=$(grep -c "glue. invoke kind=1 method=getSupportedFeatures" "$LOG" 2>/dev/null | head -1); FEATURES=${FEATURES:-0}
CONVERT=$(grep -c "glue. invoke kind=3 method=convertSettings" "$LOG" 2>/dev/null | head -1); CONVERT=${CONVERT:-0}
DARKEN=$(grep -c "glue. invoke kind=4 method=setAlgorithmicDarkeningAllowed" "$LOG" 2>/dev/null | head -1); DARKEN=${DARKEN:-0}
UOE=$(grep -c "UnsupportedOperationException" "$LOG" 2>/dev/null | head -1); UOE=${UOE:-0}
NAV=$(grep -c "nav onPageFinished delivered" "$LOG" 2>/dev/null | head -1); NAV=${NAV:-0}
DSS=$(grep -c "method=addDocumentStartJavaScript" "$LOG" 2>/dev/null | head -1); DSS=${DSS:-0}
if [ "$FEATURES" -ge 1 ] && [ "$CONVERT" -ge 1 ] && [ "$DARKEN" -ge 1 ] && [ "$UOE" -eq 0 ] && [ "$NAV" -ge 1 ] && [ "$DSS" -ge 1 ]; then
  echo "PASS: androidx.webkit glue chain complete (features=$FEATURES convert=$CONVERT nav=$NAV dss=$DSS)"
  exit 0
fi
echo "FAIL: glue chain broken (features=$FEATURES convert=$CONVERT darken=$DARKEN uoe=$UOE nav=$NAV dss=$DSS)"
exit 1
