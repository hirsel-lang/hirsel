extern fn hirsel_core_hostfile_drop(ctx: u64, handle: u64) noalloc
extern fn hirsel_core_host_op(ctx: u64, op: u8, id: u64, buf: u64, mode: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_listen(ctx: u64, net: u64, family: u8, hi: u64, lo: u64, port: u16, backlog: u16, site: u64) -> AddressReply noalloc
extern fn hirsel_core_telemetry_emit(name: u32, data: u64, len: u64) noalloc
extern fn hirsel_core_net_split(ctx: u64, socket: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_net_local_addr(ctx: u64, key: u64, site: u64) -> AddressReply noalloc
extern fn hirsel_core_host_send_pair(ctx: u64, writer: u64, head: u64, tail: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_recv_bounded(ctx: u64, reader: u64, buffer: u64, max: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_serving_entry(ctx: u64, role: u64) -> u64 noalloc
extern fn hirsel_core_serving_fields(ctx: u64, out: u64, entry: u64) noalloc
extern fn hirsel_core_lifecycle_session(ctx: u64, entry: u64) -> u64 noalloc
extern fn hirsel_core_front_session(ctx: u64, entry: u64) -> u64 noalloc
extern fn hirsel_core_startup_scratch(ctx: u64, entry: u64) -> u64 noalloc
extern fn hirsel_core_host_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_dir_entry(ctx: u64, op: u8, id: u64, name: u64, data: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_dir_restrict(ctx: u64, id: u64, bits: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_dir_cwd_relative(ctx: u64, id: u64, data: u64, room: u64, site: u64) -> Reply noalloc
// The fixture binds this name to the address of its nested static rows.
extern fn hirsel_core_nested_rows() -> u64 noalloc
extern fn memcpy(dst: u64, src: u64, n: u64) -> u64 noalloc
extern fn memset(dst: u64, byte: u64, n: u64) -> u64 noalloc
extern fn memcmp(a: u64, b: u64, n: u64) -> i32 noalloc
extern fn bcmp(a: u64, b: u64, n: u64) -> i32 noalloc
extern fn bzero(dst: u64, n: u64) noalloc
extern fn memmove(dst: u64, src: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_sha512_blocks(state: u64, data: u64, n: u64) noalloc
extern fn hirsel_core_sha1_compress(state: u64, data: u64, n: u64) noalloc
extern fn hirsel_core_alloc(ctx: u64, reserved: u64, n: u64, a: u64, charge: u64, overflow: bool, kind: u8) -> Allocation noalloc
