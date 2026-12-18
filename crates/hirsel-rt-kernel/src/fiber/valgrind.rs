#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(include_str!("valgrind.S"));

pub(crate) fn valgrind_request(default: u64, code: u64, [a1, a2, a3, a4]: [usize; 4]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        unsafe extern "C" {
            fn hs_valgrind_request(default: u64, args: *const u64) -> u64;
        }
        let args = [code, a1 as u64, a2 as u64, a3 as u64, a4 as u64, 0];
        // SAFETY: the request reads six words and retains no pointer to them.
        unsafe { hs_valgrind_request(default, args.as_ptr()) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (code, a1, a2, a3, a4);
        default
    }
}

pub(super) fn stack_register(start: *const u8, end: *const u8) -> u64 {
    valgrind_request(0, 0x1501, [start.addr(), end.addr(), 0, 0])
}
pub(super) fn stack_deregister(id: u64) {
    valgrind_request(0, 0x1502, [id as usize, 0, 0, 0]);
}
