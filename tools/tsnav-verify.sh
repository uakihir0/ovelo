#!/bin/sh
# tsnav-verify.sh — query-arg deep-link matching regression gate
# (cont.7789). Boots the reflectrepro fixture, whose composition builds
# three NavHosts: a type-safe route object with query-defaulted args, a
# string route with `{arg}` query placeholders, and a path-arg control.
#
# Regression coverage: android.net.Uri.getQueryParameters (plural) had no
# implementation arm and fell through to the raw-query-string fallback,
# returning a String in a List<String> slot. androidx navigation's
# NavDeepLink.parseQuery iterates the pattern's query values looking for
# `{arg}` placeholders; with the whole query returned verbatim the
# placeholder scan found nothing, every query-arg deep link regex was
# built wrong (escaped literal, empty arg list), matchRoute always
# answered null, and NavGraphNavigator refused the start destination
# with "not a direct child of this NavGraph". This broke every
# type-safe-navigation compose app (K-9 onboarding included) — the
# singular getQueryParameter worked, hiding the defect from probes.
#
# Asserts all three landing lines plus the runtime navigate() landing.
#
# exit 0 = all landed; exit 1 = regression; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@"* >/dev/null 2>&1; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/tsnav-verify.log 2>&1 &)
sleep 120
pkill -f "ovelo run" 2>/dev/null || true
ok=1
for line in "cc tsnav => home landed" "cc strnav => home landed" "cc pathnav => home landed" "cc tsnav => second landed"; do
    if ! grep -q "$line" /tmp/tsnav-verify.log 2>/dev/null; then
        echo "FAIL: missing '$line'"
        ok=0
    fi
done
if grep -q "is not a direct child" /tmp/tsnav-verify.log 2>/dev/null; then
    echo "FAIL: NavGraphNavigator rejected a filled start route"
    ok=0
fi
if [ "$ok" -eq 1 ]; then
    echo "PASS tsnav"
    exit 0
fi
exit 1
