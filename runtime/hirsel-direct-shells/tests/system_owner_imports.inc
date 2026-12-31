extern fn __errno_location() -> u64 noalloc
extern fn calloc(n: u64, w: u64) -> u64 noalloc
extern fn free(p: u64) noalloc
extern fn _exit(status: i32) noalloc
extern fn pthread_create(id: u64, attr: u64, entry: fn(u64) -> u64 nowait, arg: u64) -> i32 noalloc
extern fn pthread_join(id: u64, out: u64) -> i32 noalloc
extern fn clock_gettime(id: i32, ts: u64) -> i32 noalloc
extern fn sigpending(set: u64) -> i32 noalloc
extern fn sigtimedwait(set: u64, info: u64, timeout: u64) -> i32 noalloc
extern fn read(fd: i32, data: u64, n: u64) -> i64 noalloc
extern fn write(fd: i32, data: u64, n: u64) -> i64 noalloc
