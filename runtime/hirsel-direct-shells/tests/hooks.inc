extern fn unsetenv(key: u64) -> i32 noalloc
extern fn open(path: u64, flags: i32, mode: u32) -> i32 noalloc
extern fn read(fd: i32, data: u64, n: u64) -> i64 noalloc
extern fn close(fd: i32) -> i32 noalloc
extern fn unlink(path: u64) -> i32 noalloc
extern fn pipe(fds: u64) -> i32 noalloc
extern fn memcmp(a: u64, b: u64, n: u64) -> i32 noalloc
extern fn hirsel_core_frame_admit(ctx: u64, n: u64, overflow: bool) -> Allocation noalloc
extern fn hirsel_core_frame_refund(ctx: u64, n: u64) noalloc
extern fn hirsel_core_test_inline_admission(ctx: u64, n: u64, site: u64, emit: bool) -> bool noalloc
struct HookSpawn { task: u64, requested: u64, available: u64, status: u8 }
extern fn hirsel_core_spawn_unit(ctx: u64, tasks: u64, n: u64, input: u64, entry: u64, site: u64) -> HookSpawn noalloc
