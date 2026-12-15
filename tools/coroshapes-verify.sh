#!/bin/sh
# coroshapes-verify.sh — coroutine/compose-machinery regression gate
# (cont.7405). Boots the reflectrepro fixture and asserts the exact-shape
# probe battery that exonerates the dispatcher/flow/effect machinery in
# every shape the feeder search chain uses:
#   launchJoin/withContextIO/flowOn/channelFlow — primitives
#   flowOnMainCollect        — collect on Main + flowOn producer, long pre-emit suspension
#   flowOnNestedWithContext  — flowOn producer whose first action is a nested
#                              withContext(IO) blocking section (exact feeder
#                              getSiteMetaData topology)
#   arraySetCast             — androidx ArraySet -> ArrayList.addAll -> indexed
#                              get + interface cast (exact EmojiCompat flush shape)
#   fxImmediate/fxRestart/fxDelay300 — real compose LaunchedEffect dispatch,
#                              keyed restart, delay inside composition context
#   handlerScopeLaunch       — composition-EXTERNAL main-callback launch into
#                              rememberCoroutineScope (exact click-handler shape)
#   dnsResolve               — real InetAddress resolution
# exit 0 = all pass; exit 1 = a shape broke; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@"* >/dev/null 2>&1; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/coroshapes-verify.log 2>&1 &)
# the probe battery is sequential in one thread; each probe passes in
# well under a second when healthy but carries up-to-10s timeout paths,
# and compose fx probes need a few frames. 75s absorbs contention.
sleep 75
pkill -f "ovelo run" 2>/dev/null || true
fail=""
check() {
    if ! grep -q "$1" /tmp/coroshapes-verify.log 2>/dev/null; then
        fail="$fail $2"
    fi
}
check "cc launchJoin => join=true" launchJoin
check "cc withContextIO => r=42" withContextIO
check "cc flowOn => r=7" flowOn
check "cc channelFlow => r=9" channelFlow
check "cc flowOnMainCollect => done=true r=31" flowOnMainCollect
check "cc flowOnNestedWithContext => done=true r=84" flowOnNestedWithContext
check "cc arraySetCast => size=2 sum=3" arraySetCast
check "cc fxImmediate => fired" fxImmediate
check "cc fxRestart => fired" fxRestart
check "cc fxDelay300 => fired" fxDelay300
check "cc handlerScopeLaunch => fired" handlerScopeLaunch
check "cc fxCollectFlowOn => r=84" fxCollectFlowOn
check "cc fxSurviveChurn => alive" fxSurviveChurn
check "cc fxSurviveStructural => alive" fxSurviveStructural
check "cc fxSurviveRapidRestart => alive" fxSurviveRapidRestart
check "cc fxMidChurnLaunch => alive" fxMidChurnLaunch
check "cc fxRapidRestart => final-alive" fxRapidRestart
check "cc mainDispatchBasic => done=true" mainDispatchBasic
check "cc dnsResolve => local=1" dnsResolve
if [ -z "$fail" ]; then
    echo "PASS: all coroutine/compose machinery shapes green"
    exit 0
fi
echo "FAIL: broken shapes:$fail"
exit 1
