---
name: racepin
description: Deterministically widen and reproduce thread-level race conditions on Linux x86_64 binaries without recompiling or root, using ptrace and DR0-DR3 hardware breakpoints.
---

# racepin

Use `racepin` when a suspected concurrency bug (check-then-act, TOCTOU, lock-free interleaving, ABA, or lifecycle race) rarely triggers under normal scheduling.

## Core Commands

1. **Discover breakpoint targets** in an unstripped or debug binary:
   `racepin symbols ./target_bin --filter <substr> --json`
2. **Widen a single thread's critical window**:
   `racepin delay --point <symbol|file:line|0xaddr> --delay-ms 30 --json -- ./target_bin`
3. **Force a two-thread rendezvous and deterministic release order**:
   `racepin barrier --point-a <locA> --point-b <locB> --hold-ms 2000 --release-order b-first --gap-ms 15 --json -- ./target_bin`
4. **Coordinate externally across processes**:
   `racepin hold --point <loc> --control-dir /tmp/rp --hold-ms 3000 --json -- ./target_bin`
   Wait for `/tmp/rp/ready.json`, perform the colliding action, then create `/tmp/rp/release`.

## Verdict Discipline

Always inspect the JSON receipt: confirm `verdict == "triggered"` (and `rendezvous_count >= 1` for `barrier`). A clean exit with `verdict == "not_triggered"` means the breakpoint was never hit—fix the point location rather than assuming the code is race-free.
