extern fn hirsel_core_tape_run(input: u64, entry: fn(u64, u64, u64) -> u8) -> u8 noalloc
extern fn hirsel_core_tape_issue(ctx: u64, op: u8, site: u64) -> u64 noalloc
extern fn hirsel_core_tape_time(ctx: u64, value: u64, error: u64) -> Outcome noalloc
extern fn hirsel_core_tape_terminal(ctx: u64) -> u64 noalloc
extern fn hirsel_core_tape_write(ctx: u64, data: u64, n: u64, site: u64) -> u64 noalloc
extern fn hirsel_core_tape_wrote(ctx: u64, operand: u64, done: u64, error: u64) -> Outcome noalloc

@private_kernel
fn registered_time(ctx: u64, op: u8, site: u64) -> Outcome noalloc {
    let state = c.hirsel_core_tape_issue(ctx, op, site)
    if state == 0 {
        live_clock(op)
    } else if rt.load64(state) == 2 {
        c.hirsel_core_tape_time(ctx, 0, 0)
    } else {
        let read = live_clock(op)
        c.hirsel_core_tape_time(ctx, read.value, read.error)
    }
}

// `sizing` asks for the window. The grant already holds whether the stream is a terminal, so
// only the size of one adds frames.
@private_kernel
fn registered_terminal(ctx: u64, sizing: u64, mode: u8, site: u64) -> Outcome noalloc {
    let fd = rt.load32(rt.borrow(LiveConfig, config_of(ctx)).base.input + 48)
    let known = c.hirsel_core_tape_terminal(ctx)
    if mode != 8u8 || sizing > 1 || !granted(ctx, 5) {
        denied()
    } else if known == 0 {
        result(live_terminal(fd), 0, 0)
    } else if known == 1 {
        result(0, 0, 0)
    } else if sizing == 0 {
        result(1 << 32, 0, 0)
    } else {
        let state = c.hirsel_core_tape_issue(ctx, 181u8, site)
        c.hirsel_core_tape_time(
            ctx,
            if rt.load64(state) == 2 {
                0
            } else {
                live_terminal(fd) & 0xffffffff
            },
            0,
        )
    }
}
