// /proc/self/exe
const disk_proc: Inline[u64, 2] = [0x65732f636f72702f, 0x6578652f666c]

@private_kernel
fn disk_image_path(path: u64) -> bool noalloc {
    rt.copy(path, rt.global(disk_proc), 15)
    true
}

extern fn __errno_location() -> u64 noalloc

@private_kernel
fn disk_reset_errno() noalloc { rt.store32(c.__errno_location(), 0) }
