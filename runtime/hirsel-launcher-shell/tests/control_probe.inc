extern fn hirsel_core_os_run(input: u64, names: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc
extern fn mkstemp(path: u64) -> i32 noalloc
extern fn rename(src: u64, dst: u64) -> i32 noalloc
extern fn getenv(key: u64) -> u64 noalloc
extern fn unsetenv(key: u64) -> i32 noalloc
extern fn hirsel_core_test_inline_admission(ctx: u64, charge: u64, site: u64, emit: bool) -> bool noalloc
extern fn strlen(p: u64) -> u64 noalloc
extern fn memcmp(a: u64, b: u64, n: u64) -> i32 noalloc
struct Outcome { value: u64, error: u64, written: u64, status: u8, kind: u8 }
extern fn hirsel_core_env_len(ctx: u64, handle: u64, site: u64) -> Outcome noalloc
