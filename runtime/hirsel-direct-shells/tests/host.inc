struct Process { outcome: Reply, input: u64, output: u64, err: u64 }
struct StatOutcome { outcome: Reply, inode: u64 }
struct Component { run: fn(u64, u64) -> () }
extern fn hirsel_core_entry_grant(config: u64, kind: u8, ordinal: u64) -> u64 noalloc
extern fn hirsel_core_host_send_secret(ctx: u64, key: u64, wire: u64, secrets: u64, marks: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_clock_advance_to(ctx: u64, hand: u64, mono: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_cancel(ctx: u64, task: u64) noalloc
extern fn hirsel_core_protected_invoke(ctx: u64, entry: u64, keys: u64, count: u64, random: u64, a: u64, b: u64, len: u64, uses: u64, src: u64, out: u64, site: u64) -> Reply noalloc
extern fn __hirsel_settings_install(table: u64) noalloc
extern fn hirsel_data_decode_block(state: u64, block: u64) -> u8 noalloc
extern fn hirsel_core_data_decode(ctx: u64, witness: u64, input: u64, bytes_in: u64, depth: u64, nodes: u64, collection: u64, decoded: u64, comparison: u64, diagnostics: u64, validation_steps: u64, validation_bytes: u64, out: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_host_dir_restrict(ctx: u64, id: u64, subset: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_dir_entry(ctx: u64, op: u8, id: u64, name: u64, data: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_at(ctx: u64, op: u8, id: u64, offset: u64, buf: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_stat(ctx: u64, op: u8, id: u64, name: u64, mode: u8, site: u64) -> StatOutcome noalloc
extern fn hirsel_core_host_udp_bind_group(ctx: u64, net: u64, family: u8, hi: u64, lo: u64, port: u16, opts: u64, members: u16, steer: u32, out: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_adopt_unix_listener(ctx: u64, fd: u64) -> Reply noalloc
extern fn hirsel_core_host_accept_unix(ctx: u64, key: u64, kind: u8, clock: u64, at: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_exec_spawn(ctx: u64, port: u64, program: u64, args: u64, env: u64, dir: u64, path: u64, mode: u8, b: u16, d: u16, site: u64) -> Process noalloc
extern fn hirsel_core_exec_signal(ctx: u64, handle: u64, signal: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_exec_wait(ctx: u64, handle: u64, kind: u8, clock: u64, at: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_provide_net(ctx: u64, n: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_call_secret(ctx: u64, call: u64, index: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_tls_connect(ctx: u64, net: u64, key: u64, name: u64, trust: u8, roots: u64, alpn: u64, chain: u64, secret: u64, protocol: u64, peer: u64, kind: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
