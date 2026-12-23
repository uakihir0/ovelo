#!/usr/bin/env python3
"""apksim-oracle: render ground truth for an APK with apksim (real AOSP
framework on a JVM) and optionally capture ovelo's render of the same app,
producing a side-by-side comparison plus exact frame data.

apksim must be installed (`brew install aglose/apksim/apksim`). It runs
headless; no window appears. The control protocol is line-based TCP on
127.0.0.1:<port>; this tool is self-contained (no apksim repo checkout
needed).

Usage:
  apksim-oracle.py <apk-file-or-package> [--drive 'tap-text Skip' 'wait 2000' ...]
                   [--port N] [--shot out.png] [--viewtree out.txt] [--keep]

Examples:
  # Wikipedia feed ground truth (skip onboarding first):
  apksim-oracle.py /tmp/wikipedia.apk --drive 'tap-text Skip' 'wait 3000' \
      --shot /tmp/wiki-truth.png --viewtree /tmp/wiki-tree.txt

  # Just the first frame:
  apksim-oracle.py /tmp/mentalmath.apk --shot /tmp/mm-truth.png

Notes:
- First launch of an APK builds caches; allow extra time.
- Screenshots are device pixels (822x1782 default phone, density 2).
- `nodes` dumps compose semantics; `viewtree` dumps classic frames with
  screen positions — the exact ground truth for ovelo's measurement work.
- Some apps crash apksim's DEX→JVM translation (R8/obfuscation edge cases)
  where ovelo's interpreter survives: the oracle is complementary, not
  universal.
"""
import os
import socket
import subprocess
import sys
import time


def ctl(port, commands, timeout=30):
    last_err = None
    for _ in range(200):
        try:
            s = socket.create_connection(("127.0.0.1", port), timeout=1)
            break
        except OSError as e:
            last_err = e
            time.sleep(0.1)
    else:
        sys.exit(f"apksim-oracle: nothing listening on control port {port}: {last_err}")
    f = s.makefile("rw")
    s.settimeout(timeout)
    out = []
    for cmd in commands:
        parts = cmd.split()
        if parts and parts[0] == "wait":
            time.sleep(int(parts[1]) / 1000.0)
            continue
        f.write(cmd + "\n")
        f.flush()
        line = f.readline().strip()
        out.append(f"{cmd} -> {line}")
    s.close()
    return out


def main():
    args = sys.argv[1:]
    if not args or args[0] in ("-h", "--help"):
        print(__doc__)
        return
    apk = args[0]
    drive, port, shot, tree, nodes = [], 7470, None, None, None
    keep = False
    i = 1
    while i < len(args):
        a = args[i]
        if a == "--drive":
            i += 1
            while i < len(args) and not args[i].startswith("--"):
                drive.append(args[i])
                i += 1
            continue
        if a == "--port":
            port = int(args[i + 1]); i += 2; continue
        if a == "--shot":
            shot = args[i + 1]; i += 2; continue
        if a == "--viewtree":
            tree = args[i + 1]; i += 2; continue
        if a == "--nodes":
            nodes = args[i + 1]; i += 2; continue
        if a == "--keep":
            keep = True; i += 1; continue
        i += 1

    if not os.path.exists(apk):
        sys.exit(f"apksim-oracle: no such apk: {apk}")
    log = open("/tmp/apksim-oracle.log", "w")
    proc = subprocess.Popen(
        ["apksim", "--headless", "--control", str(port), apk],
        stdout=log, stderr=subprocess.STDOUT,
    )
    try:
        cmds = ["settle 8000"] + drive
        if shot:
            cmds.append(f"shot {shot}")
        if tree:
            cmds.append(f"viewtree {tree}")
        if nodes:
            cmds.append(f"nodes")
        for line in ctl(port, cmds):
            print(line)
        if nodes:
            # nodes replies on one line; print full answer
            pass
    finally:
        if keep:
            print(f"apksim still running on port {port} (pid {proc.pid})")
        else:
            try:
                ctl(port, ["quit"], timeout=3)
            except SystemExit:
                pass
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
    print("done")


if __name__ == "__main__":
    main()
