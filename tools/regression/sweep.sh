#!/bin/bash
# regression boot sweep — boots verified apps, captures the window.
# usage: sweep.sh [app ...]; default list below.
# pass signature: distinct, non-449742 capture sizes (449742 = PKG_INVALID/no-window).
PROBE=${PROBE:-/tmp/ovelo-probe-fixed}
APPS=${@:-"com.paultirk.yatoo app.vger.voyager com.dowardev.onespend com.superproductivity.superproductivity com.bombfork.opensecretsanta app.hexodus.ios au.how2vote.app ca.leradar.app com.flasskamp.subz com.openear.www com.uli.bokyfivavahana2 dev.margani.ghest io.github.choganhq.chogan solar.orrery.android com.blackbox.app de.duenndns.gmdice org.fossify.math com.chess.clock com.StudyDesk.app app.hkTransport me.zakharenka.sudoku org.moire.opensudoku"}
pkill -f ovelo-probe 2>/dev/null; sleep 1
for app in $APPS; do
  rm -rf ~/.ovelo/store/apps/$app@*/data 2>/dev/null
  (env OVELO_PICKER_CANCEL=1 $PROBE run $app >/tmp/sweep-$app.log 2>&1 &)
  sleep 5
  python3 -c "
import subprocess
subprocess.run(['screencapture','-x','-R','620,99,360,812','/tmp/sweep-$app.png'])" 2>/dev/null
  pkill -f ovelo-probe 2>/dev/null; sleep 1
  sz=$(stat -f%z "/tmp/sweep-$app.png" 2>/dev/null || echo 0)
  if [ "$sz" = "449742" ] || [ "$sz" = "0" ]; then echo "FAIL $app ($sz)"; else echo "boot-ok $app ($sz)"; fi
done
