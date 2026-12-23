extern fn hirsel_core_tape_run(input: u64, entry: fn(u64, u64, u64) -> u8) -> u8 noalloc
extern fn hirsel_core_tape_time(state: u64, op: u8, value: u64, error: u64) -> Outcome noalloc

@private_kernel
fn registered_time(ctx: u64, op: u8) -> Outcome noalloc {
    let state = rt.load64(config_of(ctx) + 456)
    if state == 0 {
        live_clock(op)
    } else if rt.load64(state) == 2 {
        c.hirsel_core_tape_time(state, op, 0, 0)
    } else {
        let read = live_clock(op)
        c.hirsel_core_tape_time(state, op, read.value, read.error)
    }
}
