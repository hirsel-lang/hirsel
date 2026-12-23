extern fn hirsel_core_tape_run(input: u64, entry: fn(u64, u64, u64) -> u8) -> u8 noalloc
extern fn hirsel_core_tape_issue(ctx: u64, op: u8) -> u64 noalloc
extern fn hirsel_core_tape_time(ctx: u64, value: u64, error: u64) -> Outcome noalloc

@private_kernel
fn registered_time(ctx: u64, op: u8) -> Outcome noalloc {
    let state = c.hirsel_core_tape_issue(ctx, op)
    if state == 0 {
        live_clock(op)
    } else if rt.load64(state) == 2 {
        c.hirsel_core_tape_time(ctx, 0, 0)
    } else {
        let read = live_clock(op)
        c.hirsel_core_tape_time(ctx, read.value, read.error)
    }
}
