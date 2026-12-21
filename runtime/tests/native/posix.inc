extern fn read(fd: i32, buf: u64, size: u64) -> i64 noalloc
extern fn write(fd: i32, buf: u64, size: u64) -> i64 noalloc
extern fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32 noalloc
extern fn waitpid(pid: i32, status: u64, options: i32) -> i32 noalloc
