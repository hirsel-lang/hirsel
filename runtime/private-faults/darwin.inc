extern fn _NSGetExecutablePath(path: u64, size: u64) -> i32 noalloc
extern fn __error() -> u64 noalloc

@private_kernel
fn disk_image_path(path: u64) -> bool noalloc {
    let size = rt.stack_alloc(8, 8)
    rt.store64(size, 4096)
    c._NSGetExecutablePath(path, size) == 0i32
}

@private_kernel
fn disk_reset_errno() noalloc { rt.store32(c.__error(), 0) }

extern fn proc_pidfdinfo(pid: i32, fd: i32, flavor: i32, buf: u64, size: i32) -> i32 noalloc

// PROC_PIDFDPIPEINFO distinguishes pipe descriptors from vnode FIFOs.
// pipe_info ends with pipe_handle, pipe_peerhandle and two u32 fields.
@private_kernel
fn fault_pipe_id(fd: u64) -> u64 noalloc {
    let buf = rt.stack_alloc(512, 8)
    let n = c.proc_pidfdinfo(c.getpid(), rt.i32(fd), 6i32, buf, 512i32)
    // Compare the writing endpoint even when descriptors are opposite ends.
    if n >= 24i32 && n <= 512i32 {
        let handle = rt.load64(buf + rt.u64(n) - 24)
        let peer = rt.load64(buf + rt.u64(n) - 16)
        if fd == 0 && peer != 0 { peer } else { handle }
    } else { 0 }
}
