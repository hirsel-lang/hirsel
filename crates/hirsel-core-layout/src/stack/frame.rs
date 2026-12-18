unsafe extern "C" {
    fn hs_fiber_start() -> !;
}

pub type Entry = unsafe extern "C" fn(*mut u8, *mut u8) -> !;
#[cfg(target_arch = "x86_64")]
pub fn initial_frame(entry: Entry, first: *mut u8, second: *mut u8) -> [u64; 8] {
    // From the stack pointer up: the control words hs_switch restores (MXCSR's default
    // 0x1F80 and the x87 control word's 0x037F), r15, r14, r13, r12, rbx, rbp, the return
    // address. After the return the stack pointer is 16-aligned, as `hs_fiber_start`'s call needs.
    [
        0x037F_u64 << 32 | 0x1F80,
        0,
        entry as usize as u64,
        second as u64,
        first as u64,
        0,
        0,
        hs_fiber_start as *const () as usize as u64,
    ]
}

#[cfg(target_arch = "aarch64")]
pub fn initial_frame(entry: Entry, first: *mut u8, second: *mut u8) -> [u64; 22] {
    // From the stack pointer up: x19 .. x28, x29 (frame pointer), x30 (return address),
    // d8 .. d15, FPCR and padding. FPCR=0 selects nearest-even, gradual underflow
    // and masked exceptions. x19, x20 and x21 carry the arguments and the entry.
    let mut words = [0u64; 22];
    words[0] = first as u64;
    words[1] = second as u64;
    words[2] = entry as usize as u64;
    words[11] = hs_fiber_start as *const () as usize as u64;
    words
}
