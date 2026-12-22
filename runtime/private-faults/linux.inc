// /proc/self/exe
const disk_proc: Inline[u64, 2] = [0x65732f636f72702f, 0x6578652f666c]

@private_kernel
fn disk_image_path(path: u64) -> bool noalloc {
    rt.copy(path, rt.global(disk_proc), 15)
    true
}

extern fn __errno_location() -> u64 noalloc
extern fn openat(dir: i32, name: u64, flags: i32, mode: u32) -> i32 noalloc
extern fn fdopendir(fd: i32) -> u64 noalloc
extern fn closedir(cursor: u64) -> i32 noalloc

@private_kernel
fn disk_reset_errno() noalloc { rt.store32(c.__errno_location(), 0) }

// A named FIFO also reports S_IFIFO. Only kernel pipefs is anonymous.
@private_kernel
fn fault_pipe_id(fd: u64) -> u64 noalloc {
    let buf = rt.stack_alloc(160, 8)
    if c.hirsel_core_host_fstatfs(fd, buf) == 0 && rt.load64(buf) == 0x50495045
        && c.hirsel_core_host_fstat(fd, buf) == 0 && (stat_mode(buf) & 0xf000) == 0x1000 {
        rt.load64(buf + 8)
    } else { 0 }
}
