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

Prefer `--receipt <FILE>` when the child process writes to `stdout` so the JSON receipt is stored cleanly in `<FILE>` without mixing with child output (passing `--json` alongside `--receipt` emits to both).

Always inspect both `verdict` and `child_outcome` in the JSON receipt: `verdict == "triggered"` (and `rendezvous_count >= 1` for `barrier`) proves only that the scheduling window was hit—it does NOT assess application correctness on its own. Use `--exit-policy strict` in CI regression checks (exit `3` on `not_triggered`, propagates child exit code otherwise) or `--exit-policy child` to propagate the target process exit status. Default `--exit-policy tool` exits `0` for backward compatibility.
