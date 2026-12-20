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
