extern fn openat(dir: i32, name: u64, flags: i32, mode: u32) -> i32 noalloc
extern fn unlinkat(dir: i32, name: u64, flags: i32) -> i32 noalloc
extern fn arc4random_buf(data: u64, n: u64) noalloc
extern fn hirsel_core_host_fstat(fd: u64, out: u64) -> u64 noalloc
extern fn hirsel_core_host_pread(fd: u64, data: u64, n: u64, offset: u64) -> u64 noalloc
extern fn hirsel_core_host_getpid() -> u64 noalloc
extern fn hirsel_core_host_proc_pidpath(pid: u64, buf: u64, size: u64) -> u64 noalloc
extern fn hirsel_core_host_mkdtemp(path: u64) -> u64 noalloc
extern fn hirsel_core_host_fclonefileat(src: u64, dir: u64, name: u64, flags: u64) -> u64 noalloc
extern fn hirsel_core_host_fchmod(fd: u64, mode: u64) -> u64 noalloc
extern fn hirsel_core_host_unlinkat(dir: u64, name: u64, flags: u64) -> u64 noalloc
extern fn hirsel_core_host_fcntl(fd: u64, cmd: u64, arg: u64) -> u64 noalloc
extern fn hirsel_core_host_spawn(image: u64, cwd: u64, report: u64, sources: u64, limits: u64, group: u64, parent: u64, argv: u64, envp: u64, pidfd: u64, buf: u64) -> u64 noalloc

@private_kernel
fn status(rc: i32) -> u64 noalloc {
    if rc == -1i32 { 0 - rt.errno() } else { rt.u64(rc) }
}
