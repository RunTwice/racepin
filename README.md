# racepin

**Unprivileged, zero-recompile Linux x86_64 thread race window amplifier and rendezvous barrier** built on `ptrace` (`PTRACE_SEIZE`) and per-thread hardware debug registers (`DR0`–`DR3`).

[![CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml/badge.svg)](https://github.com/RunTwice/racepin/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## Why `racepin`?

Concurrency bugs—check-then-act races, TOCTOU windows, lock-free interleavings, ABA bugs, and teardown/use-after-free races—often hide in nanosecond timing windows. Adding `sleep()` calls requires editing and recompiling the target, while software `INT3` breakpoints patch shared executable memory and race across threads.

`racepin` uses Linux x86_64 **per-thread hardware execution breakpoints (`DR0`–`DR3`)**:

- **Zero recompile, zero source edits**: target any compiled Linux x86_64 binary (C, C++, Rust, Go) by symbol name (mangled or demangled), `symbol+0xoffset`, DWARF `file:line`, or hex address.
- **Unprivileged**: works without `root` on standard `yama.ptrace_scope=1` hosts by spawning the target command directly.
- **Per-thread isolation**: stepping a thread over a hardware breakpoint only clears that single thread's local `DR7` enable bit, so concurrent threads never miss hits.
- **Deterministic two-point rendezvous**: freeze Thread A at Point A until Thread B reaches Point B, then release in a chosen order (`b-first`, `a-first`, or `together`) with a controlled `--gap-ms` and hard timeout auto-release so tests never deadlock.
- **Machine-readable JSON receipts**: distinguishes `verdict: "triggered"` from `verdict: "not_triggered"` (anti-false-green verification for CI and coding agents).

## Install & Build

Requires Linux x86_64 and Rust 1.75+.

```bash
cargo install --git https://github.com/RunTwice/racepin
# or build locally:
cargo build --release
```

## Quick Start

### 1. Discover breakpoint locations

```bash
racepin symbols ./my_server --filter withdraw --json
```

### 2. Force a two-thread race with `barrier`

Suppose Thread A checks `balance >= 80`, calls `before_deduct()`, and deducts `80`, while Thread B concurrently runs `concurrent_withdraw()` 10ms later. Natively the race never occurs; with `racepin`:

```bash
racepin barrier \
  --point-a before_deduct \
  --point-b concurrent_withdraw \
  --hold-ms 2000 \
  --release-order b-first \
  --gap-ms 25 \
  --json -- ./bank_race
```

Thread A pauses at `before_deduct`, Thread B arrives at `concurrent_withdraw`, `racepin` releases B first, waits `25ms`, then releases A—turning a flaky race into a 100% deterministic failure.

### 3. Widen a single critical section with `delay`

```bash
racepin delay --point src/cache.cpp:142 --delay-ms 30 --json -- ./cache_test
```

### 4. Coordinate across separate processes with `hold`

```bash
racepin hold --point commit_prepare --control-dir /tmp/rp --hold-ms 5000 --json -- ./worker
# External coordinator waits for /tmp/rp/ready.json, injects the colliding action,
# then releases the paused thread:
touch /tmp/rp/release
```

### 5. Attach to an existing PID (`attach`)

```bash
racepin attach --pid 12345 --duration-ms 5000 --point handle_req --delay-ms 20 --json
```

> **Note on `yama.ptrace_scope=1`:** Linux restricts non-root `PTRACE_SEIZE` on unrelated existing PIDs unless `ptrace_scope=0`, `CAP_SYS_PTRACE` is granted, or the target calls `prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY)`. Spawning via `racepin delay/barrier/hold ... -- <cmd>` works unprivileged under `ptrace_scope=1`.

## Limitations

- **Linux x86_64 only**: relies on x86_64 `DR0`–`DR3` debug registers via `ptrace`.
- **Up to 4 hardware breakpoints** simultaneously (`DR0`–`DR3`).
- **PIE and non-PIE supported** via `/proc/<pid>/maps` load-bias calculation.
- Designed for **native binaries** (C/C++/Rust/Go); JIT-compiled runtimes that move code addresses dynamically are out of scope.

## Related Projects

Part of the [RunTwice](https://github.com/RunTwice) verification toolkit:

- [`RunTwice/runtwice`](https://github.com/RunTwice/runtwice) — White-box verification toolkit & playbooks for coding agents.
- [`RunTwice/subsim`](https://github.com/RunTwice/subsim) — Clean-room C++17 header-only submodule deterministic simulation testing (DST) kernel.

## License

MIT — see [LICENSE](LICENSE).
