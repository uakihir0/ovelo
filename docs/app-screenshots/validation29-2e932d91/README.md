# validation batch 29 at 2e932d91

- com.nic.roam: CORRECT — GPS speedometer shows "0 / searching for GPS",
  correct degraded behavior on macOS (no GPS hardware)
- smsscheduler: PARTIAL — "Schedule a message" header renders, content empty
- tictactoe: CRASH — native segv pc=0x0 (null function pointer in JNI
  native path, libGDX game); log: lr=00000001026eed58. Native/JNI leaf.
- clock31: root activity finishes immediately after onCreate — lifecycle leaf
