<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img alt="racepin" src="assets/logo-light.svg" width="240">
  </picture>
</p>

<p align="center">
  <strong>Unprivileged, zero-recompile Linux x86_64 thread race window amplifier and rendezvous barrier.</strong><br>
  Built on <code>ptrace (PTRACE_SEIZE)</code> and per-thread hardware debug registers (<code>DR0–DR3</code>).
</p>

<p align="center">
  <a href="https://github.com/RunTwice/racepin/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/RunTwice/racepin/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/RunTwice/racepin/releases"><img alt="Release" src="https://img.shields.io/github/v/release/RunTwice/racepin"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-blue.svg"></a>
  <img alt="Linux x86_64" src="https://img.shields.io/badge/platform-Linux%20x86__64-0f172a">
</p>

<p align="center">
  <img src="assets/demo.svg" alt="racepin demo: turning a 0/5 hidden check-then-act race into a 100% deterministic failure" width="800">
</p>

> Using an AI coding agent? Point it at [`llms.txt`](llms.txt) or [`skills/racepin/SKILL.md`](skills/racepin/SKILL.md) for the exact CLI and anti-false-green receipt contract.

## Why `racepin` instead of ...?

| Approach | Needs recompile? | Needs root? | Deterministic thread order? | Trade-off |
| --- | --- | --- | --- | --- |
| **`racepin`** | **No** | **No** (spawn mode) | **Yes** (`barrier` + `--release-order`) | Linux x86_64 only; up to 4 hardware slots (`DR0–DR3`) |
| `sleep()` / stress loops | Yes | No | No (flaky) | Slow, pollutes prod code, rarely reproduces tight windows |
| ThreadSanitizer / `-race` | Yes | No | No (observes what happens) | Finds *unprotected* accesses, cannot force rare interleavings |
| `rr` (record/replay) | No | Usually no | Replay only (chaos mode helps) | High overhead; hard to force one specific A→B ordering |
| `bpftrace` `uprobe` | No | **Yes** (root/CAP_BPF) | Delay only | Cannot pair two threads at a rendezvous barrier |
| `gdb` breakpoint scripts | No | No (spawn mode) | Fragile | `INT3` patches shared text memory and slows all threads |

## Install

**Prebuilt static Linux x86_64 binary (`musl`, zero glibc dependency)** (from [Releases](https://github.com/RunTwice/racepin/releases)):

```bash
TAG=v0.1.3
curl -sSL "https://github.com/RunTwice/racepin/releases/download/${TAG}/racepin-${TAG}-x86_64-unknown-linux-musl.tar.gz" | tar -xz
install -m 755 "racepin-${TAG}-x86_64-unknown-linux-musl/racepin" ~/.local/bin/racepin
```

**Or build from source with Cargo:**

```bash
cargo install --git https://github.com/RunTwice/racepin
```

## Quick Start & Runnable Examples

- **[`examples/01-cpp-check-then-act/`](examples/01-cpp-check-then-act/)** — Natively passes 5/5 runs; `racepin barrier --release-order b-first --gap-ms 25` triggers `OVERDRAFT_BUG` (exit `42`) deterministically.
- **[`examples/02-cross-process-hold/`](examples/02-cross-process-hold/)** — Pauses a worker via `hold`, waits for `ready.json`, performs an external action, and releases via a control file.

```bash
# Discover breakpoint locations (mangled or demangled C++/Rust symbols)
racepin symbols ./my_server --filter withdraw --json

# Force a two-thread rendezvous and deterministic release order
racepin barrier \
  --point-a before_deduct \
  --point-b concurrent_withdraw \
  --hold-ms 2000 \
  --release-order b-first \
  --gap-ms 25 \
  --json -- ./bank_race

# Widen a single DWARF file:line window (PIE and non-PIE supported)
racepin delay --point src/cache.cpp:142 --delay-ms 30 --json -- ./cache_test

# Coordinate externally across separate processes
racepin hold --point commit_prepare --control-dir /tmp/rp --hold-ms 5000 --json -- ./worker
# Wait for /tmp/rp/ready.json, trigger colliding request, then:
touch /tmp/rp/release
```

## FAQ

### How do I reproduce a Linux C++ or Rust race condition without recompiling or root?
Spawn the binary under `racepin barrier` or `racepin delay`. Because `racepin` uses `PTRACE_SEIZE` on a child process it spawns, it works unprivileged under standard `yama.ptrace_scope=1` hosts and places per-thread `DR0–DR3` execution breakpoints without modifying source code or binary instructions.

### Why didn't `racepin attach --pid <PID>` work without root?
Under Linux `yama.ptrace_scope=1`, non-root tracers cannot attach to unrelated running processes unless the target calls `prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY)`, `ptrace_scope` is `0`, or the tracer has `CAP_SYS_PTRACE`. Use spawn mode (`racepin delay/barrier/hold ... -- <cmd>`) when unprivileged.

### How should CI or regression scripts handle exit codes?
Spawn commands (`delay`, `barrier`, `hold`) accept `--exit-policy tool|child|strict` (default `tool`, exiting `0` for backward compatibility). `child` propagates the target exit code (`128 + sig` for signals). `strict` exits `3` if the breakpoint/barrier was `not_triggered`, and otherwise propagates the target exit code—preventing CI from silently passing when a test fails or misses its breakpoint. Every JSON receipt also reports `child_outcome` (`exited_zero`, `exited_nonzero`, `signaled`, or `still_running`) separately from scheduling `verdict` (`triggered` / `not_triggered`).

### How do I keep JSON receipts separate from the child process's stdout?
Pass `--receipt <FILE>` (on `delay`, `barrier`, `hold`, or `attach`) to write the pretty JSON receipt to `<FILE>` while leaving `stdout` exclusively for the target process. Adding `--json` as well emits the receipt to both `<FILE>` and `stdout`.

### How does `racepin` prevent false-green test results?
Every command emits a JSON receipt with `verdict: "triggered"` or `"not_triggered"` alongside `hits_by_slot` and `rendezvous_count`. An exit code of `0` with `verdict: "not_triggered"` means the breakpoint was never reached—fix the target `<LOC>` rather than assuming the code is race-free.

## Limitations

- **Linux x86_64 only**: relies on x86_64 `DR0`–`DR3` debug registers via `ptrace`.
- **Static `musl` solves user-space libc compatibility, not kernel permissions**: target hosts still need kernel `ptrace` support and appropriate `yama.ptrace_scope` permissions for `attach` mode (spawn mode works unprivileged under `ptrace_scope=1`).
- **Up to 4 hardware breakpoints** simultaneously (`DR0`–`DR3`).
- **PIE and non-PIE supported** via `/proc/<pid>/maps` load-bias calculation.
- Designed for **native binaries** (C/C++/Rust/Go); JIT runtimes that relocate code dynamically are out of scope.

## Related Projects

Part of the [RunTwice](https://github.com/RunTwice) verification toolkit:

- [`RunTwice/runtwice`](https://github.com/RunTwice/runtwice) — White-box verification toolkit & 16-topic verification matrix for coding agents.
- [`RunTwice/subsim`](https://github.com/RunTwice/subsim) — Clean-room C++17 header-only submodule deterministic simulation testing (DST) kernel.

## License

MIT — see [LICENSE](LICENSE).
