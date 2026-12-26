extern fn dlsym(handle: u64, name: u64) -> u64 noalloc
extern fn strlen(path: u64) -> u64 noalloc
extern fn pthread_create(id: u64, attr: u64, main: fn(u64) -> u64, arg: u64) -> i32 noalloc
extern fn pthread_join(id: u64, result: u64) -> i32 noalloc
extern fn pthread_detach(id: u64) -> i32 noalloc
extern fn pthread_attr_init(attr: u64) -> i32 noalloc
extern fn pthread_attr_setstacksize(attr: u64, n: u64) -> i32 noalloc
extern fn pthread_key_create(key: u64, destructor: fn(u64)) -> i32 noalloc
extern fn pthread_getspecific(key: u64) -> u64 noalloc
extern fn pthread_setspecific(key: u64, value: u64) -> i32 noalloc
extern fn hirsel_core_host_signalfd4(fd: u64, mask: u64, flags: u64) -> u64 noalloc
extern fn hirsel_core_host_rt_sigprocmask(how: u64, mask: u64, old: u64) -> u64 noalloc
extern fn hirsel_core_sha256_blocks(state: u64, data: u64, blocks: u64) noalloc
extern fn hirsel_core_socket_drop(ctx: u64, key: u64) noalloc
extern fn hirsel_core_socket_cross_ok(ctx: u64, key: u64) -> bool noalloc
extern fn hirsel_core_live_sockets(cfg: u64) -> u64 noalloc
extern fn hirsel_core_socket_waits(ctx: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_tls_hello_drop(ctx: u64, handle: u64) noalloc
extern fn hirsel_core_hse1_drop(ctx: u64, handle: u64) noalloc
extern fn hirsel_core_file_drop(ctx: u64, handle: u64) noalloc
extern fn hirsel_core_poll_port(ctx: u64, served: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_drop_call(ctx: u64, id: u64) noalloc
extern fn hirsel_core_reactor_controls() -> u64 noalloc
extern fn hirsel_core_reactor_publish(dir: u64, report: u64) -> bool noalloc
struct RequestRow { next: u64, id: u64, words: Inline[u64,11], data: u64, length: u64, dst: u64, room: u64, written: u64, reply: u64, secret: u64, completion: u64, prev: u64, waiter: u64, wake: u64, timer: u64, deadline: u64 }
extern fn hirsel_core_host_read(fd: u64, data: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_host_write(fd: u64, data: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_host_close(fd: u64) -> u64 noalloc
extern fn hirsel_core_host_nofile_raise() noalloc
extern fn hirsel_core_host_dir_fd(ctx: u64, form: u64, id: u64, out: u64) -> bool noalloc
struct DirHandle { key: u64, peer: u64, kind: u64, rights: u64 }
extern fn hirsel_core_shared_poll(ctx: u64, pass: u64) -> u64 noalloc
extern fn hirsel_core_group_drain(group: u64) -> u64 noalloc
struct IoMember { state: u64, tail: u64, woken: u64, ticket: u64, head: u64, group: u64, unused: Inline[u64,2] }
struct IoGroup { drain: u64, woken: u64, idle: u64, armed: u64, fired: u64, next: u64, poller: u64, fd: u64, members: u64, first: u64, ticket: Inline[u64,10], unused: Inline[u64,4] }
struct UnitEntry { bridge: fn(u64, u64, u64) -> u8, adapter: u64, layout: TaskLayout }

extern fn calloc(n: u64, width: u64) -> u64 noalloc
extern fn free(p: u64) noalloc
extern fn hirsel_core_reactor_interrupt(r: u64, close: bool) -> u64 noalloc
