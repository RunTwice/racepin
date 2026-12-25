# Changelog

All notable changes to `racepin` are documented in this file.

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
