#!/bin/bash
# emu-shot.sh — capture a reference screenshot of an APK running in the
# stock Android emulator, for side-by-side comparison with ovelo captures.
#
# Runs on a REAL Apple Silicon Mac (nested virtualization is unavailable
# inside the Devin session VM, so this script is driven through Devin's
# local-machine access).
#
# usage: emu-shot.sh <apk-path> <package> [out.png] [settle-secs]
# env:   ANDROID_SDK (default ~/Library/Android/sdk), AVD (default ovelo-hvf)
#
# The script boots the emulator if it is not already running, installs
# (or reinstalls) the APK, launches its launcher activity, waits, and
# writes a PNG screencap. Framebuffer-size output; no cropping — the
# comparison composer scales it next to ovelo's logical-size capture.

set -e
APK="$1"
PKG="$2"
OUT="${3:-/tmp/emu_${PKG}.png}"
SETTLE="${4:-10}"
SDK="${ANDROID_SDK:-$HOME/Library/Android/sdk}"
AVD="${AVD:-ovelo-hvf}"
ADB="$SDK/platform-tools/adb"
EMU="$SDK/emulator/emulator"

if [ ! -x "$ADB" ]; then
    echo "missing adb at $ADB — install Android SDK platform-tools" >&2
    exit 1
fi

# boot if no device is up
if ! "$ADB" devices 2>/dev/null | grep -q 'emulator-'; then
    echo "[emu-shot] booting avd $AVD"
    nohup "$EMU" -avd "$AVD" -no-snapshot-save -gpu swiftshader_indirect \
        -no-boot-anim >/tmp/emu-boot.log 2>&1 &
    for i in $(seq 1 90); do
        sleep 2
        if "$ADB" shell getprop sys.boot_completed 2>/dev/null | grep -q 1; then
            break
        fi
    done
fi

"$ADB" wait-for-device
for i in $(seq 1 30); do
    if "$ADB" shell getprop sys.boot_completed 2>/dev/null | grep -q 1; then
        break
    fi
    sleep 2
done
echo "[emu-shot] boot complete"

"$ADB" install -r -g "$APK" >/dev/null 2>&1 || "$ADB" install -r "$APK" >/dev/null

# resolve launcher activity and start it
ACT=$("$ADB" shell "cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER $PKG" 2>/dev/null | tr -d '\r' | tail -1)
if [ -z "$ACT" ] || ! echo "$ACT" | grep -q '/'; then
    echo "[emu-shot] WARN: launcher activity unresolved for $PKG (got '$ACT')" >&2
fi
"$ADB" shell am force-stop "$PKG" 2>/dev/null
"$ADB" shell monkey -p "$PKG" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
echo "[emu-shot] launched $PKG, settling ${SETTLE}s"
sleep "$SETTLE"

"$ADB" exec-out screencap -p >"$OUT"
echo "[emu-shot] wrote $OUT ($(stat -f%z "$OUT" 2>/dev/null || stat -c%s "$OUT") bytes)"
