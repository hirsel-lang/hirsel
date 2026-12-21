struct Allocation { ptr: u64, requested: u64, available: u64 }
extern fn hirsel_core_context_new(amount: u64) -> u64 noalloc
extern fn hirsel_core_task_bind(ctx: u64) noalloc
extern fn hirsel_core_task_start(ctx: u64) -> Allocation noalloc
extern fn hirsel_core_context_free(ctx: u64) noalloc
extern fn hirsel_core_limit_enter(ctx: u64, n: u64) -> Allocation noalloc
extern fn hirsel_core_limit_exit(ctx: u64) noalloc
extern fn hirsel_core_region_slot_alloc(ctx: u64, slot: u64, n: u64, a: u64, charge: u64, overflow: bool) -> Allocation noalloc
extern fn hirsel_core_region_alloc(ctx: u64, r: u64, n: u64, a: u64, charge: u64, overflow: bool) -> Allocation noalloc
extern fn hirsel_core_region_lower_charge(r: u64, index: u64, prior: u64, keep: u64) noalloc
extern fn hirsel_core_region_close(r: u64) noalloc
extern fn hirsel_core_text_copy_in(ctx: u64, dst: u64, slot: u64, src: u64, site: u64) -> u8 noalloc
extern fn memcmp(a: u64, b: u64, n: u64) -> i32 noalloc
extern fn _exit(status: i32) noalloc
