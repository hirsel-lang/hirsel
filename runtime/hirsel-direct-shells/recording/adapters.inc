extern fn hirsel_core_tape_run(input: u64, names: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc
extern fn hirsel_core_tape_issue(ctx: u64, op: u8, site: u64) -> u64 noalloc
extern fn hirsel_core_tape_time(ctx: u64, value: u64, error: u64) -> Outcome noalloc
extern fn hirsel_core_tape_terminal(ctx: u64) -> u64 noalloc
extern fn hirsel_core_tape_write(ctx: u64, data: u64, n: u64, site: u64) -> u64 noalloc
extern fn hirsel_core_tape_wrote(ctx: u64, operand: u64, done: u64, error: u64) -> Outcome noalloc
