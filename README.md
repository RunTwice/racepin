<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img alt="racepin" src="assets/logo-light.svg" width="184">
  </picture>
</p>

<p align="center">
  <strong>English</strong> ·
  <a href="docs/zh-CN/README.md">简体中文</a> ·
  <a href="docs/zh-TW/README.md">繁體中文</a> ·
  <a href="docs/ja/README.md">日本語</a> ·
  <a href="docs/ko/README.md">한국어</a> ·
  <a href="docs/es/README.md">Español</a> ·
  <a href="docs/fr/README.md">Français</a> ·
  <a href="docs/de/README.md">Deutsch</a> ·
  <a href="docs/pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — Reproduce a Linux race condition without recompiling

`racepin` helps you test a suspected thread interleaving in an existing Linux x86_64 binary. Choose where two threads should meet, set which one resumes first, then check the program's result. You need a hypothesis about where the race happens.

[Quickstart](https://runtwice.github.io/racepin/) · [Release v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](LICENSE) · [Agent guide](llms.txt) · [Run the example](#quick-start--runnable-examples)

## Why did two withdrawals of 80 leave a balance of −60?

An account starts at 100. One thread checks the balance, releases the lock and waits. A second thread withdraws 80. The first then deducts another 80 using its stale decision. Each balance access holds a lock, yet the combined operation can overdraw the account.

In the [C++ check-then-act example](examples/01-cpp-check-then-act/README.md), the script expects five ordinary runs to pass. The controlled run checks two separate facts. When a coding agent proposes a fix, ask it to report both for the regression test.

| Question | Evidence in the example |
| --- | --- |
| Did both threads reach the selected points? | `verdict` is `triggered` and `rendezvous_count` is at least 1. |
| Did the program violate the balance rule? | The example prints `OVERDRAFT_BUG` and exits with code 42. |

## Install

Use Linux x86_64 with permission to trace your own child processes. The [v0.1.3 release](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) includes a static musl binary. To download and check it in a fresh directory, use the following commands.

```sh
(
  set -e
  pkg=racepin-v0.1.3-x86_64-unknown-linux-musl
  url=https://github.com/RunTwice/racepin/releases/download/v0.1.3
  curl -fLO "$url/$pkg.tar.gz"
  curl -fLO "$url/$pkg.tar.gz.sha256"
  sha256sum -c "$pkg.tar.gz.sha256"
  tar -xzf "$pkg.tar.gz"
  install -Dm755 "$pkg/racepin" "$HOME/.local/bin/racepin"
)
export PATH="$HOME/.local/bin:$PATH"
```

Or build the tagged release with Rust 1.85+ and Cargo.

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**Version check.** The examples use [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md). The [development branch](skills/racepin/SKILL.md) adds `--receipt`, `--exit-policy` and `child_outcome`. Check `racepin --help` to see which options your build supports. [Compare versions](https://github.com/RunTwice/racepin/compare/v0.1.3...main).

## Quick Start & Runnable Examples

With `racepin` on your `PATH`, use Git, Bash, Python 3 and g++ with C++17 support to run the bank example.

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

The [script](examples/01-cpp-check-then-act/run.sh) compiles the sample once, then uses the same binary for the ordinary and controlled runs. Look for `OVERDRAFT_BUG balance=-60` and `EXAMPLE_01_OK`. The script succeeds when it reproduces the bug. The [walkthrough](examples/01-cpp-check-then-act/README.md) explains how the assertions would change for a fix.

| Task | Command |
| --- | --- |
| Find a symbol in an existing program | `racepin symbols` |
| Widen a timing window at one location | `racepin delay` |
| Coordinate two threads and choose which resumes first | `racepin barrier` · [C++ withdrawal example](examples/01-cpp-check-then-act/README.md) |
| Coordinate with a separate process | `racepin hold` · [worker example](examples/02-cross-process-hold/run.sh) |
| Observe a running process where permission allows | `racepin attach` |

See `racepin --help` for arguments and [the CLI reference](llms.txt) for location formats and JSON fields.

## Why `racepin` instead of ...?

- **Stress loops** repeatedly sample schedules. Use `racepin` when you can name the two events you want to coordinate.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)** helps discover unsynchronized memory accesses. In the bank example, each balance access holds a lock, yet another thread can spend the money between the check and the deduction.
- **[rr](https://rr-project.org/)** replays a recorded execution. Use `racepin` to try a suspected ordering before you have a failing recording.

## FAQ

### How do I reproduce a Linux C++ or Rust race condition without recompiling or root?

Use an existing binary with identifiable locations on a host that allows tracing your own child process. Pick the two events you suspect, use the [barrier example](examples/01-cpp-check-then-act/README.md) as a reference and check the program's result independently.

### Why didn't `racepin attach --pid <PID>` work without root?

Linux policy can allow tracing a program you launch and restrict attaching to an unrelated running process. Check your host and container policies before choosing the mode.

### How should CI or regression scripts handle exit codes?

In v0.1.3, inspect the JSON scheduling `verdict` and the child's `exit_code` or `exit_signal` separately. For a regression test, check that the intended event occurred and the program preserved your invariant.

On **main**, `delay`, `barrier` and `hold` support `--exit-policy tool|child|strict`. The default `tool` reports tool success. `child` propagates the child outcome. `strict` exits 3 if the requested event was missed and otherwise propagates the child outcome. The JSON field `child_outcome` distinguishes a zero exit, a nonzero exit, a signal and a still-running process.

### How do I keep JSON receipts separate from the child process's stdout?

On **main**, use `--receipt <FILE>` with `delay`, `barrier`, `hold` or `attach`. Adding `--json` also emits the receipt to stdout. With **v0.1.3**, the bank example keeps stdout available for JSON by sending the sample program's diagnostic to stderr.

### How does `racepin` prevent false-green test results?

A `not_triggered` verdict leaves the requested schedule untested. For a barrier, `triggered` means the threads met. Whether that led to an overdraft is a separate assertion. See the [example checks](examples/01-cpp-check-then-act/run.sh).

## Limitations

- **Linux x86_64 only.** `racepin` uses `ptrace` and up to four hardware breakpoint slots (`DR0–DR3`). The static binary still needs kernel support and tracing permissions.
- **Native binaries.** C, C++, Rust and Go programs need identifiable code locations. Both PIE and non-PIE binaries are supported. File and line locations require DWARF debug information. JIT code that moves at runtime is outside scope.
- **Selected scheduling points.** Other work still depends on the host scheduler. A successful test covers the order you exercised.

## Related Projects

[RunTwice](https://github.com/RunTwice) helps developers and coding agents verify code changes with tests that exercise the behavior at risk.

- [runtwice](https://github.com/RunTwice/runtwice) checks whether a test suite catches a regression you specify.
- [subsim](https://github.com/RunTwice/subsim) simulates crashes and network partitions in C++17 modules.

## License

MIT · [License text](LICENSE).
