# Changelog

All notable changes to `racepin` are documented in this file.

## [0.1.3] - 2026-12-26
### Fixed
- Accept `static-pie linked` `musl` ELF binaries in `release.yml` and explicitly verify zero `NEEDED` dynamic libraries via `readelf -d`.
- Fix `clippy::collapsible_if` and `clippy::needless_range_loop` in `src/tracer.rs`, apply `cargo fmt --all`, and ignore `dtolnay/rust-toolchain` in Dependabot to preserve the pinned MSRV `1.85` CI check.

## [0.1.2] - 2026-12-26
### Changed
- Ship statically linked `x86_64-unknown-linux-musl` release binaries (eliminating host glibc coupling), verify the final release binary against both runnable examples, and publish `SHA256SUMS`.
- Track `Cargo.lock`, declare verified `rust-version = "1.85"` (MSRV), and derive CLI version dynamically via `env!("CARGO_PKG_VERSION")`.
- Group Dependabot updates and ignore breaking `0.x` minor bumps for `cpp_demangle`, `gimli`, and `object` to protect MSRV.

### Added
- Integration tests for `racepin attach --pid` (verifying hit + clean target continuation after detach) and mangled C++ namespace symbol resolution (`demo::inner::compute_step`).
- CI gates for `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`, runnable examples, MSRV `1.85` check, SHA-pinned Actions v7, and `ci-gate`.
- `.github/release.yml` for categorized auto-generated release notes.

## [0.1.1] - 2026-12-25
### Added
- Prebuilt Linux x86_64 release binary GitHub Actions workflow (`.github/workflows/release.yml`) with SHA-256 checksums.
- Runnable examples under `examples/01-cpp-check-then-act/` and `examples/02-cross-process-hold/`.
- Dark/light SVG logos, terminal demo SVG (`assets/demo.svg`), `llms.txt` agent spec, and `.github/dependabot.yml`.
- Comparison table (`racepin` vs `sleep()`, TSan, `rr`, `bpftrace`, `gdb`) and FAQ section in `README.md`.

## [0.1.0] - 2026-12-25
### Added
- Initial public release: `symbols`, `delay`, `barrier`, `hold`, and `attach` commands.
- Unprivileged `PTRACE_SEIZE` + per-thread `DR0–DR3` hardware breakpoint engine with `PTRACE_EVENT_CLONE` propagation and non-blocking hold timeouts.
- Mangled/demangled C++/Rust symbols, `symbol+0xoffset`, DWARF `file:line`, PIE/non-PIE load bias resolution, and anti-false-green JSON receipts.
