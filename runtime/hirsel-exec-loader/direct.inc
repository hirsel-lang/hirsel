extern fn hirsel_core_sha256_blocks(state: u64, data: u64, blocks: u64) noalloc
extern fn hirsel_core_host_read(fd: u64, data: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_host_write(fd: u64, data: u64, n: u64) -> u64 noalloc
extern fn getenv(key: u64) -> u64 noalloc
extern fn hirsel_core_host_close(fd: u64) -> u64 noalloc
extern fn hirsel_core_host_pair(out: u64) -> u64 noalloc
extern fn hirsel_core_host_reap(child: u64, info: u64, flags: u64) -> u64 noalloc
extern fn hirsel_core_host_beneath(dir: u64, path: u64, flags: u64, mode: u64, links: u64, buf: u64) -> u64 noalloc
extern fn hirsel_core_host_mmap(addr: u64, n: u64, prot: u64, flags: u64, fd: u64, offset: u64) -> u64 noalloc
extern fn hirsel_core_host_munmap(addr: u64, n: u64) -> u64 noalloc
