struct Reply { value: u64, error: u64, written: u64, status: u8, kind: u8 }
struct AddrReply { value: u64, error: u64, written: u64, status: u8, family: u8, high: u64, low: u64, port: u16 }
extern fn hirsel_core_os_run(input: u64, names: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc
extern fn hirsel_core_live_sockets(cfg: u64) -> u64 noalloc
extern fn hirsel_core_host_clock(ctx: u64, op: u8, id: u64, carrier: u64, mode: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_io(ctx: u64, op: u8, id: u64, carrier: u64, mode: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_op(ctx: u64, op: u8, id: u64, carrier: u64, mode: u8, site: u64) -> Reply noalloc
extern fn hirsel_core_host_listen(ctx: u64, net: u64, family: u8, hi: u64, lo: u64, port: u16, backlog: u16, site: u64) -> AddrReply noalloc
extern fn hirsel_core_host_connect(ctx: u64, net: u64, family: u8, hi: u64, lo: u64, port: u16, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_accept(ctx: u64, listener: u64, until: u8, clock: u64, deadline: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_host_connect_unix(ctx: u64, net: u64, root: u64, path: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_net_split(ctx: u64, socket: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_net_join(ctx: u64, reader: u64, writer: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_send_pair(ctx: u64, writer: u64, head: u64, tail: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_recv_ready(ctx: u64, reader: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_recv_bounded(ctx: u64, reader: u64, buffer: u64, max: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_socket_drop(ctx: u64, socket: u64) noalloc
extern fn hirsel_core_host_udp_bind(ctx: u64, net: u64, family: u8, hi: u64, lo: u64, port: u16, opts: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_host_udp_local_addr(ctx: u64, socket: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_host_udp_send(ctx: u64, socket: u64, data: u64, packets: u64, until: u8, clock: u64, deadline: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_seal(ctx: u64, source: u64, uses: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_wrap(ctx: u64, kek: u64, secret: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_ticket_key(ctx: u64, random: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_share(ctx: u64, secret: u64) -> u64 noalloc
extern fn hirsel_core_secret_drop(ctx: u64, secret: u64) noalloc
struct Value { size: u64, align: u64, logical: u64, clean: u64 }
struct Layout { input: Value, result: Value }
struct Spawn { task: u64, available: u64, status: u8 }
struct Join { kind: u8, causes: u64, status: u8 }
extern fn hirsel_core_spawn(ctx: u64, tasks: u64, budget: u64, input: u64, body: fn(u64, u64, u64) -> u8 nowait, layout: Layout, site: u64) -> Spawn noalloc
extern fn hirsel_core_join(ctx: u64, task: u64, dest: u64, site: u64) -> Join noalloc
extern fn hirsel_core_provide_dir(ctx: u64, n: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_port_next(ctx: u64, served: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_port_reply(ctx: u64, served: u64, id: u64, tag: u64, a: u64, b: u64, d: u64, e: u64, f: u64, g: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_call_word(ctx: u64, id: u64, index: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_call_payload(ctx: u64, id: u64, field: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_provide_clock(ctx: u64, mono: u64, wall: u64, site: u64) -> Reply noalloc
struct WaitChannel { sender: u64, receiver: u64, available: u64, status: u8 }
struct WaitSend { kind: u8, status: u8 }
struct WaitReceive { kind: u64, available: u64 }
extern fn hirsel_core_conn_new(ctx: u64, n: u64, room: u64, cross: u64, logical: u64, site: u64) -> WaitChannel noalloc
extern fn hirsel_core_conn_receive(ctx: u64, ch: u64, data: u64, site: u64, wait: bool) -> WaitReceive noalloc
extern fn hirsel_core_conn_send(ctx: u64, ch: u64, data: u64, site: u64, wait: bool) -> WaitSend noalloc
extern fn hirsel_core_inbox_drop(ctx: u64, ch: u64) -> u8 noalloc
