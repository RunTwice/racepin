mod hwbreak;
mod symbols;
mod tracer;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tracer::{run_trace, ReleaseOrder, TargetSpec, TraceMode, TraceReceipt};

fn print_usage() {
    eprintln!(
        concat!("racepin ", env!("CARGO_PKG_VERSION"), " - Unprivileged Linux x86_64 thread race window amplifier (ptrace + DR0-DR3)

USAGE:
  racepin symbols <BIN> [--filter <SUBSTR>] [--json]
  racepin delay   --point <LOC> --delay-ms <MS> [--max-hits <N>]
                  [--exit-policy tool|child|strict] [--receipt <FILE>] [--json] -- <CMD> [ARGS...]
  racepin barrier --point-a <LOC> --point-b <LOC> --hold-ms <MS>
                  [--release-order b-first|a-first|together] [--gap-ms <MS>]
                  [--max-rendezvous <N>] [--exit-policy tool|child|strict] [--receipt <FILE>] [--json] -- <CMD> [ARGS...]
  racepin hold    --point <LOC> --control-dir <DIR> --hold-ms <MS>
                  [--max-hits <N>] [--exit-policy tool|child|strict] [--receipt <FILE>] [--json] -- <CMD> [ARGS...]
  racepin attach  --pid <PID> --duration-ms <MS> (--point <LOC> --delay-ms <MS> |
                  --point-a <LOC> --point-b <LOC> --hold-ms <MS> [--release-order ...] [--gap-ms <MS>])
                  [--receipt <FILE>] [--json]

LOC FORMATS:
  <symbol>           ELF function symbol (raw or demangled C++/Rust)
  <symbol>+0x<hex>   Symbol plus byte offset
  <file>:<line>      DWARF source file and line number
  0x<hex>            ELF virtual address (PIE bias applied) or `raw:0x<hex>`
")
    );
}

fn split_cmd(args: &[String]) -> (&[String], Option<&[String]>) {
    if let Some(pos) = args.iter().position(|a| a == "--") {
        (&args[..pos], Some(&args[pos + 1..]))
    } else {
        (args, None)
    }
}

fn parse_u64_flag(name: &str, val: Option<&String>) -> Result<u64, String> {
    let s = val.ok_or_else(|| format!("missing value for {name}"))?;
    s.parse::<u64>()
        .map_err(|e| format!("invalid integer for {name} ('{s}'): {e}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExitPolicy {
    Tool,
    Child,
    Strict,
}

fn parse_exit_policy(s: &str) -> Result<ExitPolicy, String> {
    match s {
        "tool" => Ok(ExitPolicy::Tool),
        "child" => Ok(ExitPolicy::Child),
        "strict" => Ok(ExitPolicy::Strict),
        other => Err(format!(
            "invalid --exit-policy '{other}' (expected tool, child, or strict)"
        )),
    }
}

fn child_exit_status(receipt: &TraceReceipt) -> i32 {
    if let Some(sig) = receipt.exit_signal {
        128 + sig
    } else if let Some(c) = receipt.exit_code {
        if c == 0 {
            0
        } else {
            let masked = c & 0xff;
            if masked == 0 {
                1
            } else {
                masked
            }
        }
    } else {
        0
    }
}

fn exit_code_for_policy(receipt: &TraceReceipt, policy: ExitPolicy) -> i32 {
    match policy {
        ExitPolicy::Tool => 0,
        ExitPolicy::Child => child_exit_status(receipt),
        ExitPolicy::Strict => {
            if receipt.verdict != "triggered" {
                3
            } else if receipt.exit_code == Some(0) && receipt.exit_signal.is_none() {
                0
            } else {
                let code = child_exit_status(receipt);
                if code == 0 {
                    1
                } else {
                    code
                }
            }
        }
    }
}

fn parse_release_order(s: &str) -> Result<ReleaseOrder, String> {
    match s {
        "together" => Ok(ReleaseOrder::Together),
        "b-first" => Ok(ReleaseOrder::BFirst),
        "a-first" => Ok(ReleaseOrder::AFirst),
        other => Err(format!(
            "invalid --release-order '{other}' (expected b-first, a-first, or together)"
        )),
    }
}

fn emit_receipt(
    receipt: &TraceReceipt,
    as_json: bool,
    receipt_path: Option<&Path>,
) -> Result<(), String> {
    let json_text = if as_json || receipt_path.is_some() {
        Some(serde_json::to_string_pretty(receipt).unwrap())
    } else {
        None
    };
    if let Some(path) = receipt_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "failed to create receipt parent dir '{}': {e}",
                        parent.display()
                    )
                })?;
            }
        }
        let body = format!("{}\n", json_text.as_deref().unwrap());
        fs::write(path, body)
            .map_err(|e| format!("failed to write receipt file '{}': {e}", path.display()))?;
    }
    if receipt_path.is_some() && !as_json {
        return Ok(());
    }
    if as_json {
        println!("{}", json_text.unwrap());
    } else {
        println!(
            "racepin [{}] verdict={} child_outcome={} pid={} threads={} hits={} rendezvous={} exit={:?} sig={:?} ({} ms)",
            receipt.mode,
            receipt.verdict,
            receipt.child_outcome,
            receipt.target_pid,
            receipt.threads_seen,
            receipt.total_hits,
            receipt.rendezvous_count,
            receipt.exit_code,
            receipt.exit_signal,
            receipt.elapsed_ms
        );
        for (i, pt) in receipt.points.iter().enumerate() {
            println!(
                "  slot {}: {} -> {} (runtime 0x{:x}, hits={})",
                i,
                pt.spec,
                pt.matched,
                pt.runtime_addr,
                receipt.hits_by_slot.get(i).copied().unwrap_or(0)
            );
        }
    }
    Ok(())
}

fn run_cli() -> Result<i32, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_usage();
        return Ok(0);
    }
    if args[0] == "-V" || args[0] == "--version" {
        println!("racepin {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }

    let sub = args[0].as_str();
    let rest = &args[1..];

    match sub {
        "symbols" => {
            if rest.is_empty() {
                return Err("usage: racepin symbols <BIN> [--filter <SUBSTR>] [--json]".to_string());
            }
            let bin = PathBuf::from(&rest[0]);
            let mut filter: Option<String> = None;
            let mut as_json = false;
            let mut i = 1;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--filter" => {
                        i += 1;
                        filter = Some(rest.get(i).ok_or("missing value for --filter")?.clone());
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown flag for symbols: {other}")),
                }
                i += 1;
            }
            let syms = symbols::list_symbols(&bin, filter.as_deref())?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&syms).unwrap());
            } else {
                for s in &syms {
                    println!(
                        "0x{:016x}  {:>6}  {}  [{}]",
                        s.elf_addr, s.size, s.demangled, s.raw_name
                    );
                }
            }
            Ok(0)
        }
        "delay" => {
            let (flags, cmd_opt) = split_cmd(rest);
            let cmd = cmd_opt.ok_or("delay requires `-- <CMD> [ARGS...]`")?;
            let mut point: Option<String> = None;
            let mut delay_ms: u64 = 20;
            let mut max_hits: Option<u64> = None;
            let mut exit_policy = ExitPolicy::Tool;
            let mut receipt_path: Option<PathBuf> = None;
            let mut as_json = false;
            let mut i = 0;
            while i < flags.len() {
                match flags[i].as_str() {
                    "--point" => {
                        i += 1;
                        point = Some(flags.get(i).ok_or("missing --point")?.clone());
                    }
                    "--delay-ms" => {
                        i += 1;
                        delay_ms = parse_u64_flag("--delay-ms", flags.get(i))?;
                    }
                    "--max-hits" => {
                        i += 1;
                        max_hits = Some(parse_u64_flag("--max-hits", flags.get(i))?);
                    }
                    "--exit-policy" => {
                        i += 1;
                        let s = flags.get(i).ok_or("missing --exit-policy")?;
                        exit_policy = parse_exit_policy(s)?;
                    }
                    "--receipt" => {
                        i += 1;
                        receipt_path =
                            Some(PathBuf::from(flags.get(i).ok_or("missing --receipt")?));
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown flag for delay: {other}")),
                }
                i += 1;
            }
            let point = point.ok_or("delay requires --point <LOC>")?;
            let receipt = run_trace(
                TargetSpec::Spawn { argv: cmd.to_vec() },
                TraceMode::Delay {
                    point,
                    delay_ms,
                    max_hits,
                },
            )?;
            emit_receipt(&receipt, as_json, receipt_path.as_deref())?;
            Ok(exit_code_for_policy(&receipt, exit_policy))
        }
        "barrier" => {
            let (flags, cmd_opt) = split_cmd(rest);
            let cmd = cmd_opt.ok_or("barrier requires `-- <CMD> [ARGS...]`")?;
            let mut point_a: Option<String> = None;
            let mut point_b: Option<String> = None;
            let mut hold_ms: u64 = 2000;
            let mut release_order = ReleaseOrder::Together;
            let mut gap_ms: u64 = 10;
            let mut max_rendezvous: Option<u64> = None;
            let mut exit_policy = ExitPolicy::Tool;
            let mut receipt_path: Option<PathBuf> = None;
            let mut as_json = false;
            let mut i = 0;
            while i < flags.len() {
                match flags[i].as_str() {
                    "--point-a" => {
                        i += 1;
                        point_a = Some(flags.get(i).ok_or("missing --point-a")?.clone());
                    }
                    "--point-b" => {
                        i += 1;
                        point_b = Some(flags.get(i).ok_or("missing --point-b")?.clone());
                    }
                    "--hold-ms" => {
                        i += 1;
                        hold_ms = parse_u64_flag("--hold-ms", flags.get(i))?;
                    }
                    "--release-order" => {
                        i += 1;
                        let s = flags.get(i).ok_or("missing --release-order")?;
                        release_order = parse_release_order(s)?;
                    }
                    "--gap-ms" => {
                        i += 1;
                        gap_ms = parse_u64_flag("--gap-ms", flags.get(i))?;
                    }
                    "--max-rendezvous" => {
                        i += 1;
                        max_rendezvous = Some(parse_u64_flag("--max-rendezvous", flags.get(i))?);
                    }
                    "--exit-policy" => {
                        i += 1;
                        let s = flags.get(i).ok_or("missing --exit-policy")?;
                        exit_policy = parse_exit_policy(s)?;
                    }
                    "--receipt" => {
                        i += 1;
                        receipt_path =
                            Some(PathBuf::from(flags.get(i).ok_or("missing --receipt")?));
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown flag for barrier: {other}")),
                }
                i += 1;
            }
            let point_a = point_a.ok_or("barrier requires --point-a <LOC>")?;
            let point_b = point_b.ok_or("barrier requires --point-b <LOC>")?;
            let receipt = run_trace(
                TargetSpec::Spawn { argv: cmd.to_vec() },
                TraceMode::Barrier {
                    point_a,
                    point_b,
                    hold_ms,
                    release_order,
                    gap_ms,
                    max_rendezvous,
                },
            )?;
            emit_receipt(&receipt, as_json, receipt_path.as_deref())?;
            Ok(exit_code_for_policy(&receipt, exit_policy))
        }
        "hold" => {
            let (flags, cmd_opt) = split_cmd(rest);
            let cmd = cmd_opt.ok_or("hold requires `-- <CMD> [ARGS...]`")?;
            let mut point: Option<String> = None;
            let mut control_dir: Option<PathBuf> = None;
            let mut hold_ms: u64 = 5000;
            let mut max_hits: Option<u64> = None;
            let mut exit_policy = ExitPolicy::Tool;
            let mut receipt_path: Option<PathBuf> = None;
            let mut as_json = false;
            let mut i = 0;
            while i < flags.len() {
                match flags[i].as_str() {
                    "--point" => {
                        i += 1;
                        point = Some(flags.get(i).ok_or("missing --point")?.clone());
                    }
                    "--control-dir" => {
                        i += 1;
                        control_dir =
                            Some(PathBuf::from(flags.get(i).ok_or("missing --control-dir")?));
                    }
                    "--hold-ms" => {
                        i += 1;
                        hold_ms = parse_u64_flag("--hold-ms", flags.get(i))?;
                    }
                    "--max-hits" => {
                        i += 1;
                        max_hits = Some(parse_u64_flag("--max-hits", flags.get(i))?);
                    }
                    "--exit-policy" => {
                        i += 1;
                        let s = flags.get(i).ok_or("missing --exit-policy")?;
                        exit_policy = parse_exit_policy(s)?;
                    }
                    "--receipt" => {
                        i += 1;
                        receipt_path =
                            Some(PathBuf::from(flags.get(i).ok_or("missing --receipt")?));
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown flag for hold: {other}")),
                }
                i += 1;
            }
            let point = point.ok_or("hold requires --point <LOC>")?;
            let control_dir = control_dir.ok_or("hold requires --control-dir <DIR>")?;
            let receipt = run_trace(
                TargetSpec::Spawn { argv: cmd.to_vec() },
                TraceMode::Hold {
                    point,
                    control_dir,
                    hold_ms,
                    max_hits,
                },
            )?;
            emit_receipt(&receipt, as_json, receipt_path.as_deref())?;
            Ok(exit_code_for_policy(&receipt, exit_policy))
        }
        "attach" => {
            let mut pid: Option<libc::pid_t> = None;
            let mut duration_ms: u64 = 3000;
            let mut point: Option<String> = None;
            let mut point_a: Option<String> = None;
            let mut point_b: Option<String> = None;
            let mut delay_ms: u64 = 20;
            let mut hold_ms: u64 = 2000;
            let mut release_order = ReleaseOrder::Together;
            let mut gap_ms: u64 = 10;
            let mut receipt_path: Option<PathBuf> = None;
            let mut as_json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--pid" => {
                        i += 1;
                        pid = Some(parse_u64_flag("--pid", rest.get(i))? as libc::pid_t);
                    }
                    "--duration-ms" => {
                        i += 1;
                        duration_ms = parse_u64_flag("--duration-ms", rest.get(i))?;
                    }
                    "--point" => {
                        i += 1;
                        point = Some(rest.get(i).ok_or("missing --point")?.clone());
                    }
                    "--point-a" => {
                        i += 1;
                        point_a = Some(rest.get(i).ok_or("missing --point-a")?.clone());
                    }
                    "--point-b" => {
                        i += 1;
                        point_b = Some(rest.get(i).ok_or("missing --point-b")?.clone());
                    }
                    "--delay-ms" => {
                        i += 1;
                        delay_ms = parse_u64_flag("--delay-ms", rest.get(i))?;
                    }
                    "--hold-ms" => {
                        i += 1;
                        hold_ms = parse_u64_flag("--hold-ms", rest.get(i))?;
                    }
                    "--release-order" => {
                        i += 1;
                        let s = rest.get(i).ok_or("missing --release-order")?;
                        release_order = parse_release_order(s)?;
                    }
                    "--gap-ms" => {
                        i += 1;
                        gap_ms = parse_u64_flag("--gap-ms", rest.get(i))?;
                    }
                    "--receipt" => {
                        i += 1;
                        receipt_path = Some(PathBuf::from(rest.get(i).ok_or("missing --receipt")?));
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown flag for attach: {other}")),
                }
                i += 1;
            }
            let pid = pid.ok_or("attach requires --pid <PID>")?;
            let mode = if let (Some(a), Some(b)) = (point_a, point_b) {
                TraceMode::Barrier {
                    point_a: a,
                    point_b: b,
                    hold_ms,
                    release_order,
                    gap_ms,
                    max_rendezvous: None,
                }
            } else if let Some(p) = point {
                TraceMode::Delay {
                    point: p,
                    delay_ms,
                    max_hits: None,
                }
            } else {
                return Err(
                    "attach requires either --point <LOC> or --point-a <LOC> --point-b <LOC>"
                        .to_string(),
                );
            };
            let receipt = run_trace(TargetSpec::Attach { pid, duration_ms }, mode)?;
            emit_receipt(&receipt, as_json, receipt_path.as_deref())?;
            Ok(0)
        }
        other => Err(format!(
            "unknown subcommand '{other}' (run `racepin --help`)"
        )),
    }
}

fn main() -> ExitCode {
    match run_cli() {
        Ok(code) => ExitCode::from(code as u8),
        Err(msg) => {
            eprintln!("racepin error: {msg}");
            ExitCode::from(2)
        }
    }
}
