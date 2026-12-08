#!/bin/sh
# check-analysis-artifact.sh — artifact-version guard (cont.630 lesson):
# bytecode evidence is only valid when the analyzed dex matches the
# store-pinned apk the runtime actually executes. Verifies that an
# extracted analysis dex (arg1) was really extracted from the pinned apk
# of the given package (arg2) by comparing the apk's sha256 against the
# store blob and re-extracting the dex for comparison.
# Usage: check-analysis-artifact.sh <analysis-dex> <package> [dex-name]
# exit 0 = match; exit 1 = mismatch (evidence invalid); exit 2 = setup error
set -e
DEX="$1"
PKG="$2"
NAME="${3:-classes.dex}"
[ -f "$DEX" ] || { echo "FAIL: analysis dex $DEX missing"; exit 2; }
APPDIR=$(ls -d ~/.ovelo/store/apps/"$PKG"@* 2>/dev/null | head -1)
[ -n "$APPDIR" ] || { echo "FAIL: no store entry for $PKG"; exit 2; }
# metadata is concatenated key=value pairs; extract the apk_sha256 field
SHA=$(grep -o 'apk_sha256=[a-f0-9]*' "$APPDIR/current" 2>/dev/null | head -1 | cut -d= -f2)
[ -n "$SHA" ] || SHA=$(cat "$APPDIR/current" 2>/dev/null | tr -d '[:space:]')
BLOB=~/.ovelo/store/apks/$SHA
[ -f "$BLOB" ] || { echo "FAIL: apk blob $SHA missing"; exit 2; }
WANT=$(unzip -p "$BLOB" "$NAME" 2>/dev/null | shasum -a 256 | awk '{print $1}')
[ -n "$WANT" ] || { echo "FAIL: $NAME not in pinned apk"; exit 2; }
GOT=$(shasum -a 256 "$DEX" | awk '{print $1}')
if [ "$WANT" = "$GOT" ]; then
  echo "PASS: $DEX matches pinned $PKG apk ($NAME)"
  exit 0
fi
echo "FAIL: artifact-version mismatch — $DEX is NOT from the running $PKG apk"
echo "  analyzed: $GOT"
echo "  pinned:   $WANT"
exit 1
