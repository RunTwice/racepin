//! Non-blocking Linux x86_64 ptrace coordinator supporting delay, barrier, hold, and attach modes.

use crate::hwbreak::{
    clear_all_breakpoints, get_rip, install_breakpoints, peek_debugreg, poke_debugreg,
    set_slot_enabled, MAX_HW_SLOTS,
};
use crate::symbols::{compute_load_bias, resolve_point, ResolvedPoint};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReleaseOrder {
    Together,
    BFirst,
    AFirst,
}

#[derive(Debug, Clone)]
pub enum TraceMode {
    Delay {
        point: String,
        delay_ms: u64,
        max_hits: Option<u64>,
    },
    Barrier {
        point_a: String,
        point_b: String,
        hold_ms: u64,
        release_order: ReleaseOrder,
        gap_ms: u64,
        max_rendezvous: Option<u64>,
    },
    Hold {
        point: String,
        control_dir: PathBuf,
        hold_ms: u64,
        max_hits: Option<u64>,
    },
}

#[derive(Debug, Clone)]
pub enum TargetSpec {
    Spawn { argv: Vec<String> },
    Attach { pid: libc::pid_t, duration_ms: u64 },
}

#[derive(Debug, Serialize)]
pub struct HitRecord {
    pub seq: u64,
    pub tid: i32,
    pub slot: usize,
    pub label: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct RendezvousRecord {
    pub seq: u64,
    pub tid_a: i32,
    pub tid_b: i32,
    pub release_order: ReleaseOrder,
    pub gap_ms: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct TraceReceipt {
    pub mode: String,
    pub target_pid: i32,
    pub binary: String,
    pub load_bias: String,
    pub points: Vec<ResolvedPoint>,
    pub threads_seen: usize,
    pub hits_by_slot: Vec<u64>,
    pub total_hits: u64,
    pub rendezvous_count: u64,
    pub external_releases: u64,
    pub timeout_releases: u64,
    pub exit_code: Option<i32>,
    pub exit_signal: Option<i32>,
    pub child_outcome: String,
    pub elapsed_ms: u64,
    pub verdict: String,
    pub hits: Vec<HitRecord>,
    pub rendezvous: Vec<RendezvousRecord>,
}

struct HeldThread {
    slot: usize,
    release_at: Instant,
    reason: &'static str,
    paired: bool,
}

const PTRACE_EVENT_STOP_VAL: i32 = 128;

fn yama_ptrace_hint() -> String {
    let scope = fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope")
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    format!(
        "EPERM attaching via PTRACE_SEIZE (yama.ptrace_scope={scope}). \
         Under ptrace_scope=1, unprivileged tracers can trace processes they spawn (`racepin barrier/delay/hold ... -- <cmd>`), \
         or attach to an existing PID only if the target called prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY) or the tracer has CAP_SYS_PTRACE."
    )
}

fn ptrace_cont(tid: libc::pid_t, sig: i32) -> io::Result<()> {
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_CONT,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            sig as usize as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn ptrace_singlestep(tid: libc::pid_t, sig: i32) -> io::Result<()> {
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_SINGLESTEP,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            sig as usize as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn ptrace_seize(tid: libc::pid_t, opts: libc::c_ulong) -> io::Result<()> {
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_SEIZE,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            opts as usize as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn ptrace_interrupt(tid: libc::pid_t) -> io::Result<()> {
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_INTERRUPT,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            std::ptr::null_mut::<libc::c_void>(),
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn ptrace_detach(tid: libc::pid_t) -> io::Result<()> {
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_DETACH,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            std::ptr::null_mut::<libc::c_void>(),
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn ptrace_geteventmsg(tid: libc::pid_t) -> io::Result<u64> {
    let mut msg: libc::c_ulong = 0;
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_GETEVENTMSG,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            (&mut msg as *mut libc::c_ulong) as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(msg as u64)
}

fn spawn_and_seize(argv: &[String]) -> Result<libc::pid_t, String> {
    if argv.is_empty() {
        return Err("missing target command after `--`".to_string());
    }
    let c_args: Vec<CString> = argv
        .iter()
        .map(|a| CString::new(a.as_str()).map_err(|_| format!("NUL byte in arg: {a}")))
        .collect::<Result<_, _>>()?;
    let mut c_ptrs: Vec<*const libc::c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    c_ptrs.push(std::ptr::null());

    let mut fds = [0i32; 2];
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(format!("pipe2 failed: {}", io::Error::last_os_error()));
        }
    }
    let r_fd = fds[0];
    let w_fd = fds[1];

    let pid = unsafe { libc::fork() };
    if pid < 0 {
        unsafe {
            libc::close(r_fd);
            libc::close(w_fd);
        }
        return Err(format!("fork failed: {}", io::Error::last_os_error()));
    }

    if pid == 0 {
        // Child: wait for parent PTRACE_SEIZE sync byte, then execvp.
        unsafe {
            libc::close(w_fd);
            let mut b = 0u8;
            loop {
                let n = libc::read(r_fd, (&mut b as *mut u8) as *mut libc::c_void, 1);
                if n == 1 || n == 0 {
                    break;
                }
                if *libc::__errno_location() != libc::EINTR {
                    break;
                }
            }
            libc::close(r_fd);
            libc::execvp(c_ptrs[0], c_ptrs.as_ptr());
            libc::_exit(127);
        }
    }

    // Parent: seize child before it calls execvp.
    unsafe {
        libc::close(r_fd);
    }
    let opts = (libc::PTRACE_O_TRACEEXEC | libc::PTRACE_O_TRACECLONE | libc::PTRACE_O_EXITKILL)
        as libc::c_ulong;
    let seize_res = ptrace_seize(pid, opts);
    unsafe {
        let byte = 1u8;
        let _ = libc::write(w_fd, (&byte as *const u8) as *const libc::c_void, 1);
        libc::close(w_fd);
    }
    if let Err(e) = seize_res {
        unsafe {
            libc::kill(pid, libc::SIGKILL);
            let mut st = 0;
            libc::waitpid(pid, &mut st, 0);
        }
        if e.raw_os_error() == Some(libc::EPERM) {
            return Err(yama_ptrace_hint());
        }
        return Err(format!("PTRACE_SEIZE on child {pid} failed: {e}"));
    }
    Ok(pid)
}

fn list_proc_tids(pid: libc::pid_t) -> Result<Vec<libc::pid_t>, String> {
    let task_dir = format!("/proc/{pid}/task");
    let entries = fs::read_dir(&task_dir)
        .map_err(|e| format!("failed to read {task_dir} (is pid {pid} running?): {e}"))?;
    let mut tids = Vec::new();
    for entry in entries.flatten() {
        if let Ok(name) = entry.file_name().into_string() {
            if let Ok(tid) = name.parse::<libc::pid_t>() {
                tids.push(tid);
            }
        }
    }
    tids.sort_unstable();
    if tids.is_empty() {
        return Err(format!("no threads found under {task_dir}"));
    }
    Ok(tids)
}

fn write_hold_ready(
    control_dir: &Path,
    pid: i32,
    tid: i32,
    point: &ResolvedPoint,
    hit_count: u64,
) -> Result<(), String> {
    fs::create_dir_all(control_dir).map_err(|e| {
        format!(
            "failed to create control dir {}: {e}",
            control_dir.display()
        )
    })?;
    let payload = serde_json::json!({
        "pid": pid,
        "tid": tid,
        "point": point.spec,
        "matched": point.matched,
        "runtime_addr": format!("0x{:x}", point.runtime_addr),
        "hit_count": hit_count,
    });
    let tmp_path = control_dir.join(".ready.json.tmp");
    let final_path = control_dir.join("ready.json");
    fs::write(&tmp_path, serde_json::to_string_pretty(&payload).unwrap())
        .map_err(|e| format!("failed to write {}: {e}", tmp_path.display()))?;
    fs::rename(&tmp_path, &final_path).map_err(|e| format!("failed to rename ready.json: {e}"))?;
    Ok(())
}

pub fn run_trace(target: TargetSpec, mode: TraceMode) -> Result<TraceReceipt, String> {
    let start_time = Instant::now();
    let mode_name = match &mode {
        TraceMode::Delay { .. } => "delay",
        TraceMode::Barrier { .. } => "barrier",
        TraceMode::Hold { .. } => "hold",
    }
    .to_string();

    let point_specs: Vec<(String, &'static str)> = match &mode {
        TraceMode::Delay { point, .. } => vec![(point.clone(), "point")],
        TraceMode::Barrier {
            point_a, point_b, ..
        } => vec![(point_a.clone(), "point_a"), (point_b.clone(), "point_b")],
        TraceMode::Hold { point, .. } => vec![(point.clone(), "point")],
    };

    let mut known_tids: HashSet<i32> = HashSet::new();
    let mut dr_installed: HashSet<i32> = HashSet::new();
    let mut single_stepping: HashMap<i32, usize> = HashMap::new(); // tid -> slot to restore
    let mut held: HashMap<i32, HeldThread> = HashMap::new();

    let mut resolved_points: Vec<ResolvedPoint> = Vec::new();
    let mut bp_addrs: [Option<u64>; MAX_HW_SLOTS] = [None; MAX_HW_SLOTS];
    let mut bp_enabled: [bool; MAX_HW_SLOTS] = [false; MAX_HW_SLOTS];
    let mut armed = false;
    let mut binary_path = String::new();
    let mut load_bias: u64 = 0;

    let mut hits_by_slot: Vec<u64> = vec![0; point_specs.len()];
    let mut total_hits: u64 = 0;
    let mut rendezvous_count: u64 = 0;
    let mut external_releases: u64 = 0;
    let mut timeout_releases: u64 = 0;
    let mut hit_records: Vec<HitRecord> = Vec::new();
    let mut rendezvous_records: Vec<RendezvousRecord> = Vec::new();

    let mut exit_code: Option<i32> = None;
    let mut exit_signal: Option<i32> = None;
    let mut attach_deadline: Option<Instant> = None;

    let resolve_and_arm = |pid: libc::pid_t,
                           resolved_points: &mut Vec<ResolvedPoint>,
                           bp_addrs: &mut [Option<u64>; MAX_HW_SLOTS],
                           bp_enabled: &mut [bool; MAX_HW_SLOTS],
                           binary_path: &mut String,
                           load_bias: &mut u64|
     -> Result<(), String> {
        let exe_link = format!("/proc/{pid}/exe");
        let exe_path =
            fs::read_link(&exe_link).map_err(|e| format!("failed to read {exe_link}: {e}"))?;
        let elf_bytes = fs::read(&exe_path)
            .map_err(|e| format!("failed to read executable {}: {e}", exe_path.display()))?;
        let bias = compute_load_bias(pid, &exe_path, &elf_bytes)?;
        let mut pts = Vec::with_capacity(point_specs.len());
        for (slot, (spec, _label)) in point_specs.iter().enumerate() {
            let rp = resolve_point(&exe_path, &elf_bytes, bias, spec)?;
            bp_addrs[slot] = Some(rp.runtime_addr);
            bp_enabled[slot] = true;
            pts.push(rp);
        }
        *resolved_points = pts;
        *binary_path = exe_path.to_string_lossy().into_owned();
        *load_bias = bias;
        Ok(())
    };

    let target_pid: libc::pid_t = match &target {
        TargetSpec::Spawn { argv } => {
            let pid = spawn_and_seize(argv)?;
            known_tids.insert(pid);
            pid
        }
        TargetSpec::Attach { pid, duration_ms } => {
            let tids = list_proc_tids(*pid)?;
            let opts = libc::PTRACE_O_TRACECLONE as libc::c_ulong;
            for &tid in &tids {
                if let Err(e) = ptrace_seize(tid, opts) {
                    if e.raw_os_error() == Some(libc::EPERM) {
                        return Err(yama_ptrace_hint());
                    }
                    return Err(format!("PTRACE_SEIZE on tid {tid} failed: {e}"));
                }
                known_tids.insert(tid);
            }
            resolve_and_arm(
                *pid,
                &mut resolved_points,
                &mut bp_addrs,
                &mut bp_enabled,
                &mut binary_path,
                &mut load_bias,
            )?;
            armed = true;
            for &tid in &tids {
                ptrace_interrupt(tid)
                    .map_err(|e| format!("PTRACE_INTERRUPT on tid {tid} failed: {e}"))?;
                let mut st = 0i32;
                let w = unsafe { libc::waitpid(tid, &mut st, libc::__WALL) };
                if w == tid && libc::WIFSTOPPED(st) {
                    install_breakpoints(tid, &bp_addrs, &bp_enabled)
                        .map_err(|e| format!("install_breakpoints on tid {tid} failed: {e}"))?;
                    dr_installed.insert(tid);
                    ptrace_cont(tid, 0)
                        .map_err(|e| format!("PTRACE_CONT on tid {tid} failed: {e}"))?;
                }
            }
            attach_deadline = Some(Instant::now() + Duration::from_millis(*duration_ms));
            *pid
        }
    };

    let is_attach = matches!(target, TargetSpec::Attach { .. });

    // Helper closure to release a held thread by stepping over its breakpoint slot.
    let release_tid = |tid: i32,
                       slot: usize,
                       bp_enabled: &[bool; MAX_HW_SLOTS],
                       single_stepping: &mut HashMap<i32, usize>| {
        let _ = poke_debugreg(tid, 6, 0);
        let _ = set_slot_enabled(tid, bp_enabled, slot, false);
        single_stepping.insert(tid, slot);
        if ptrace_singlestep(tid, 0).is_err() {
            single_stepping.remove(&tid);
        }
    };

    let check_budget_exhausted = |mode: &TraceMode,
                                  total_hits: u64,
                                  rendezvous_count: u64|
     -> bool {
        match mode {
            TraceMode::Delay { max_hits, .. } => max_hits.map(|m| total_hits >= m).unwrap_or(false),
            TraceMode::Barrier { max_rendezvous, .. } => max_rendezvous
                .map(|m| rendezvous_count >= m)
                .unwrap_or(false),
            TraceMode::Hold { max_hits, .. } => max_hits.map(|m| total_hits >= m).unwrap_or(false),
        }
    };

    'main_loop: loop {
        // 1. Drain all ready kernel waitpid events without blocking.
        let mut saw_event = false;
        loop {
            let mut status: i32 = 0;
            let wpid = unsafe { libc::waitpid(-1, &mut status, libc::__WALL | libc::WNOHANG) };
            if wpid == 0 {
                break;
            }
            if wpid == -1 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                if err.raw_os_error() == Some(libc::ECHILD) {
                    break 'main_loop;
                }
                return Err(format!("waitpid failed: {err}"));
            }
            saw_event = true;
            known_tids.insert(wpid);

            if libc::WIFEXITED(status) {
                let code = libc::WEXITSTATUS(status);
                if wpid == target_pid {
                    exit_code = Some(code);
                }
                dr_installed.remove(&wpid);
                single_stepping.remove(&wpid);
                held.remove(&wpid);
                continue;
            }
            if libc::WIFSIGNALED(status) {
                let sig = libc::WTERMSIG(status);
                if wpid == target_pid {
                    exit_signal = Some(sig);
                }
                dr_installed.remove(&wpid);
                single_stepping.remove(&wpid);
                held.remove(&wpid);
                continue;
            }
            if !libc::WIFSTOPPED(status) {
                continue;
            }

            let sig = libc::WSTOPSIG(status);
            let event = (status >> 16) & 0xffff;

            // Handle exec event (spawned target has mapped the new binary).
            if event == libc::PTRACE_EVENT_EXEC {
                resolve_and_arm(
                    wpid,
                    &mut resolved_points,
                    &mut bp_addrs,
                    &mut bp_enabled,
                    &mut binary_path,
                    &mut load_bias,
                )?;
                armed = true;
                dr_installed.clear();
                install_breakpoints(wpid, &bp_addrs, &bp_enabled)
                    .map_err(|e| format!("install_breakpoints after exec on {wpid} failed: {e}"))?;
                dr_installed.insert(wpid);
                let _ = ptrace_cont(wpid, 0);
                continue;
            }

            // Handle thread creation event.
            if event == libc::PTRACE_EVENT_CLONE {
                if let Ok(child_tid) = ptrace_geteventmsg(wpid) {
                    known_tids.insert(child_tid as i32);
                }
                let _ = ptrace_cont(wpid, 0);
                continue;
            }

            // Ensure newly stopped threads inherit active hardware breakpoints before running.
            if armed
                && !dr_installed.contains(&wpid)
                && install_breakpoints(wpid, &bp_addrs, &bp_enabled).is_ok()
            {
                dr_installed.insert(wpid);
            }

            // PTRACE_EVENT_STOP (initial stop of newly cloned thread, or PTRACE_INTERRUPT).
            if event == PTRACE_EVENT_STOP_VAL {
                let _ = ptrace_cont(wpid, 0);
                continue;
            }

            // Single-step completion after stepping over an execution hardware breakpoint.
            if event == 0 && sig == libc::SIGTRAP {
                if let Some(restore_slot) = single_stepping.remove(&wpid) {
                    let _ = poke_debugreg(wpid, 6, 0);
                    let reenable = bp_enabled[restore_slot];
                    let _ = set_slot_enabled(wpid, &bp_enabled, restore_slot, reenable);
                    let _ = ptrace_cont(wpid, 0);
                    continue;
                }

                // Check hardware breakpoint status register DR6 and current RIP.
                let dr6 = peek_debugreg(wpid, 6).unwrap_or(0);
                let rip = get_rip(wpid).unwrap_or(0);
                let mut hit_slot: Option<usize> = None;
                for (slot, &enabled) in bp_enabled.iter().enumerate().take(point_specs.len()) {
                    if enabled && (dr6 & (1u64 << slot)) != 0 {
                        hit_slot = Some(slot);
                        break;
                    }
                }
                if hit_slot.is_none() {
                    for slot in 0..point_specs.len() {
                        if bp_enabled[slot] && bp_addrs[slot] == Some(rip) {
                            hit_slot = Some(slot);
                            break;
                        }
                    }
                }

                if let Some(slot) = hit_slot {
                    let _ = poke_debugreg(wpid, 6, 0);
                    hits_by_slot[slot] += 1;
                    total_hits += 1;
                    let elapsed_ms = start_time.elapsed().as_millis() as u64;
                    if hit_records.len() < 200 {
                        hit_records.push(HitRecord {
                            seq: total_hits,
                            tid: wpid,
                            slot,
                            label: point_specs[slot].1.to_string(),
                            elapsed_ms,
                        });
                    }

                    // Check if budget already reached -> disable and step past immediately.
                    let exhausted = check_budget_exhausted(&mode, total_hits, rendezvous_count);
                    match &mode {
                        TraceMode::Delay { delay_ms, .. } => {
                            if exhausted {
                                bp_enabled[slot] = false;
                            }
                            if *delay_ms == 0 {
                                release_tid(wpid, slot, &bp_enabled, &mut single_stepping);
                            } else {
                                held.insert(
                                    wpid,
                                    HeldThread {
                                        slot,
                                        release_at: Instant::now()
                                            + Duration::from_millis(*delay_ms),
                                        reason: "delay",
                                        paired: false,
                                    },
                                );
                            }
                        }
                        TraceMode::Barrier { hold_ms, .. } => {
                            if exhausted {
                                bp_enabled[0] = false;
                                bp_enabled[1] = false;
                                release_tid(wpid, slot, &bp_enabled, &mut single_stepping);
                            } else {
                                held.insert(
                                    wpid,
                                    HeldThread {
                                        slot,
                                        release_at: Instant::now()
                                            + Duration::from_millis(*hold_ms),
                                        reason: "timeout",
                                        paired: false,
                                    },
                                );
                            }
                        }
                        TraceMode::Hold {
                            control_dir,
                            hold_ms,
                            ..
                        } => {
                            if exhausted {
                                bp_enabled[slot] = false;
                            }
                            // Remove stale release trigger only if not already present before hold?
                            // Keep user-created release file if pre-staged, otherwise publish ready.json.
                            if let Some(pt) = resolved_points.get(slot) {
                                write_hold_ready(control_dir, target_pid, wpid, pt, total_hits)?;
                            }
                            held.insert(
                                wpid,
                                HeldThread {
                                    slot,
                                    release_at: Instant::now() + Duration::from_millis(*hold_ms),
                                    reason: "timeout",
                                    paired: false,
                                },
                            );
                        }
                    }
                    continue;
                }
            }

            // Forward non-breakpoint signal cleanly.
            if single_stepping.contains_key(&wpid) {
                let _ = ptrace_singlestep(wpid, sig);
            } else {
                let _ = ptrace_cont(wpid, sig);
            }
        }

        let now = Instant::now();

        // 2. Check Barrier rendezvous pairing (slot 0 + slot 1 both held).
        if let TraceMode::Barrier {
            release_order,
            gap_ms,
            max_rendezvous,
            ..
        } = &mode
        {
            let tid_a = held
                .iter()
                .find(|(_, h)| h.slot == 0 && !h.paired)
                .map(|(&t, _)| t);
            let tid_b = held
                .iter()
                .find(|(&t, h)| h.slot == 1 && !h.paired && Some(t) != tid_a)
                .map(|(&t, _)| t);

            if let (Some(ta), Some(tb)) = (tid_a, tid_b) {
                rendezvous_count += 1;
                if max_rendezvous
                    .map(|m| rendezvous_count >= m)
                    .unwrap_or(false)
                {
                    bp_enabled[0] = false;
                    bp_enabled[1] = false;
                }
                let elapsed_ms = start_time.elapsed().as_millis() as u64;
                if rendezvous_records.len() < 200 {
                    rendezvous_records.push(RendezvousRecord {
                        seq: rendezvous_count,
                        tid_a: ta,
                        tid_b: tb,
                        release_order: *release_order,
                        gap_ms: *gap_ms,
                        elapsed_ms,
                    });
                }

                match release_order {
                    ReleaseOrder::Together => {
                        if let Some(ha) = held.remove(&ta) {
                            release_tid(ta, ha.slot, &bp_enabled, &mut single_stepping);
                        }
                        if let Some(hb) = held.remove(&tb) {
                            release_tid(tb, hb.slot, &bp_enabled, &mut single_stepping);
                        }
                    }
                    ReleaseOrder::BFirst => {
                        if let Some(hb) = held.remove(&tb) {
                            release_tid(tb, hb.slot, &bp_enabled, &mut single_stepping);
                        }
                        if let Some(ha) = held.get_mut(&ta) {
                            ha.paired = true;
                            ha.reason = "rendezvous";
                            ha.release_at = now + Duration::from_millis(*gap_ms);
                        }
                    }
                    ReleaseOrder::AFirst => {
                        if let Some(ha) = held.remove(&ta) {
                            release_tid(ta, ha.slot, &bp_enabled, &mut single_stepping);
                        }
                        if let Some(hb) = held.get_mut(&tb) {
                            hb.paired = true;
                            hb.reason = "rendezvous";
                            hb.release_at = now + Duration::from_millis(*gap_ms);
                        }
                    }
                }
                saw_event = true;
            }
        }

        // 3. Check external release file in Hold mode.
        if let TraceMode::Hold { control_dir, .. } = &mode {
            if !held.is_empty() {
                let release_file = control_dir.join("release");
                if release_file.exists() {
                    let _ = fs::remove_file(&release_file);
                    let to_release: Vec<(i32, usize)> =
                        held.drain().map(|(tid, h)| (tid, h.slot)).collect();
                    for (tid, slot) in to_release {
                        external_releases += 1;
                        release_tid(tid, slot, &bp_enabled, &mut single_stepping);
                    }
                    saw_event = true;
                }
            }
        }

        // 4. Release any held threads whose delay/gap/safety-timeout expired.
        let expired: Vec<(i32, usize, &'static str)> = held
            .iter()
            .filter(|(_, h)| now >= h.release_at)
            .map(|(&tid, h)| (tid, h.slot, h.reason))
            .collect();
        for (tid, slot, reason) in expired {
            held.remove(&tid);
            if reason == "timeout" {
                timeout_releases += 1;
            }
            release_tid(tid, slot, &bp_enabled, &mut single_stepping);
            saw_event = true;
        }

        // 5. In attach mode, detach cleanly once duration expires.
        if is_attach {
            if let Some(deadline) = attach_deadline {
                if now >= deadline {
                    // Release held threads first, interrupt all live threads, clear DRs, detach.
                    let all_held: Vec<(i32, usize)> =
                        held.drain().map(|(t, h)| (t, h.slot)).collect();
                    for (tid, _slot) in all_held {
                        let _ = clear_all_breakpoints(tid);
                        let _ = ptrace_detach(tid);
                    }
                    let remaining: Vec<i32> = dr_installed.iter().copied().collect();
                    for tid in remaining {
                        if ptrace_interrupt(tid).is_ok() {
                            let mut st = 0;
                            let _ = unsafe { libc::waitpid(tid, &mut st, libc::__WALL) };
                        }
                        let _ = clear_all_breakpoints(tid);
                        let _ = ptrace_detach(tid);
                    }
                    break 'main_loop;
                }
            }
        }

        // Short sleep only when idle to avoid spinning while preserving sub-ms responsiveness.
        if !saw_event {
            let mut sleep_dur = Duration::from_micros(300);
            for h in held.values() {
                if h.release_at > now {
                    let rem = h.release_at - now;
                    if rem < sleep_dur {
                        sleep_dur = rem;
                    }
                }
            }
            std::thread::sleep(sleep_dur);
        }
    }

    let verdict = match &mode {
        TraceMode::Barrier { .. } => {
            if rendezvous_count > 0 {
                "triggered"
            } else {
                "not_triggered"
            }
        }
        TraceMode::Delay { .. } | TraceMode::Hold { .. } => {
            if total_hits > 0 {
                "triggered"
            } else {
                "not_triggered"
            }
        }
    }
    .to_string();

    let child_outcome = if exit_signal.is_some() {
        "signaled"
    } else if let Some(c) = exit_code {
        if c == 0 {
            "exited_zero"
        } else {
            "exited_nonzero"
        }
    } else if matches!(target, TargetSpec::Attach { .. }) {
        "still_running"
    } else {
        "unknown"
    }
    .to_string();

    Ok(TraceReceipt {
        mode: mode_name,
        target_pid,
        binary: binary_path,
        load_bias: format!("0x{:x}", load_bias),
        points: resolved_points,
        threads_seen: known_tids.len(),
        hits_by_slot,
        total_hits,
        rendezvous_count,
        external_releases,
        timeout_releases,
        exit_code,
        exit_signal,
        child_outcome,
        elapsed_ms: start_time.elapsed().as_millis() as u64,
        verdict,
        hits: hit_records,
        rendezvous: rendezvous_records,
    })
}
