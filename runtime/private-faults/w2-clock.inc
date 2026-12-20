@private_kernel
fn w2_wait(ctx: u64, handle: u64, site: u64) -> Outcome noalloc {
    if handle != 3 { Outcome(value: 0, error: 1, written: 0, status: 0u8, kind: 0u8) }
    else {
        turn(ctx)
        outcome(0, 0, hirsel_core_poll_cancel(ctx, site))
    }
}

@private_kernel
pub fn hirsel_core_host_sleep_until(ctx: u64, handle: u64, at: u64, site: u64) -> Outcome noalloc {
    w2_wait(ctx, handle, site)
}

@private_kernel
pub fn hirsel_core_host_sleep_until_wall(ctx: u64, handle: u64, at: u64, site: u64) -> Outcome noalloc {
    w2_wait(ctx, handle, site)
}

@private_kernel
pub fn hirsel_core_host_wait_until(ctx: u64, handle: u64, at: u64, site: u64) -> Outcome noalloc {
    w2_wait(ctx, handle, site)
}
