# Nbvcxz dictionary-build wall-clock (cont.1885, probe35 /tmp/kped35.log)

Measurement method: drain-pass epoch-ms markers (`[drain] pass#N t=<epoch-ms>`)
bracketing the PasswordEntropy/Nbvcxz methdbg activity span in the probe log.

- entropy activity lines: 30 (log lines 279209..279440 of 372246)
- nearest drain marker before: t=1797119461422 (line 277514)
- nearest drain marker after:  t=1797119461932 (line 279541)
- **span: ~510 ms**

Caveats: with the cont.1880 clinit-suspend fix the dictionary build is chunked
across quantum suspensions, so this span covers the measured continuous
activity window between drain markers, not a single unbroken activation; the
build no longer monopolizes the worker (the freeze is gone). The treedbg
firehose (306k lines in this probe) also inflates per-pass costs — a cleaner
number needs a probe with TREEDBG off.
