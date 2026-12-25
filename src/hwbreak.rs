//! Linux x86_64 hardware debug register (DR0-DR3, DR6, DR7) helpers via ptrace.

use std::io;

/// Byte offset of `u_debugreg[0]` inside `struct user` on Linux x86_64.
/// Verified against C `offsetof(struct user, u_debugreg[0])` in integration tests.
pub const USER_DEBUGREG_OFFSET: usize = 848;

pub const MAX_HW_SLOTS: usize = 4;

fn debugreg_offset(reg: usize) -> usize {
    assert!(reg < 8, "debug register index out of range: {reg}");
    USER_DEBUGREG_OFFSET + reg * std::mem::size_of::<usize>()
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn peek_debugreg(tid: libc::pid_t, reg: usize) -> io::Result<u64> {
    let off = debugreg_offset(reg);
    unsafe {
        *libc::__errno_location() = 0;
        let val = libc::ptrace(
            libc::PTRACE_PEEKUSER,
            tid,
            off as *mut libc::c_void,
            std::ptr::null_mut::<libc::c_void>(),
        );
        let err = *libc::__errno_location();
        if val == -1 && err != 0 {
            return Err(io::Error::from_raw_os_error(err));
        }
        Ok(val as u64)
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn poke_debugreg(tid: libc::pid_t, reg: usize, value: u64) -> io::Result<()> {
    let off = debugreg_offset(reg);
    unsafe {
        let rc = libc::ptrace(
            libc::PTRACE_POKEUSER,
            tid,
            off as *mut libc::c_void,
            value as usize as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn get_rip(tid: libc::pid_t) -> io::Result<u64> {
    unsafe {
        let mut regs: libc::user_regs_struct = std::mem::zeroed();
        let rc = libc::ptrace(
            libc::PTRACE_GETREGS,
            tid,
            std::ptr::null_mut::<libc::c_void>(),
            (&mut regs as *mut libc::user_regs_struct) as *mut libc::c_void,
        );
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(regs.rip)
    }
}

/// Build a Linux-accepted DR7 value enabling execution breakpoints (`RW=00`, `LEN=00`)
/// on the requested local slots (`L0..L3`, bits `2 * slot`).
pub fn build_dr7(enabled_slots: &[bool; MAX_HW_SLOTS]) -> u64 {
    let mut dr7: u64 = 0;
    for (slot, &enabled) in enabled_slots.iter().enumerate() {
        if enabled {
            // Local enable bit L_i = bit (2 * slot); RW_i = 00 (exec), LEN_i = 00 (1 byte).
            dr7 |= 1u64 << (2 * slot);
        }
    }
    dr7
}

/// Program DR0..DR3, clear DR6, and set DR7 for a stopped thread.
pub fn install_breakpoints(
    tid: libc::pid_t,
    addrs: &[Option<u64>; MAX_HW_SLOTS],
    enabled: &[bool; MAX_HW_SLOTS],
) -> io::Result<()> {
    // Disable DR7 first so half-updated addresses cannot fire prematurely.
    poke_debugreg(tid, 7, 0)?;
    for (slot, addr_opt) in addrs.iter().enumerate() {
        let addr = addr_opt.unwrap_or(0);
        if addr != 0 {
            poke_debugreg(tid, slot, addr)?;
        } else {
            poke_debugreg(tid, slot, 0)?;
        }
    }
    poke_debugreg(tid, 6, 0)?;
    let dr7 = build_dr7(enabled);
    poke_debugreg(tid, 7, dr7)?;
    Ok(())
}

/// Clear all hardware breakpoints on a stopped thread (used before detaching).
pub fn clear_all_breakpoints(tid: libc::pid_t) -> io::Result<()> {
    poke_debugreg(tid, 7, 0)?;
    for slot in 0..MAX_HW_SLOTS {
        let _ = poke_debugreg(tid, slot, 0);
    }
    let _ = poke_debugreg(tid, 6, 0);
    Ok(())
}

/// Temporarily disable a single slot in DR7 for stepping past an execution breakpoint.
pub fn set_slot_enabled(
    tid: libc::pid_t,
    enabled: &[bool; MAX_HW_SLOTS],
    override_slot: usize,
    slot_on: bool,
) -> io::Result<()> {
    let mut next = *enabled;
    next[override_slot] = slot_on;
    poke_debugreg(tid, 7, build_dr7(&next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dr7_local_enable_bits() {
        assert_eq!(build_dr7(&[true, false, false, false]), 0b0000_0001);
        assert_eq!(build_dr7(&[false, true, false, false]), 0b0000_0100);
        assert_eq!(build_dr7(&[true, true, false, false]), 0b0000_0101);
        assert_eq!(build_dr7(&[true, true, true, true]), 0b0101_0101);
    }
}
