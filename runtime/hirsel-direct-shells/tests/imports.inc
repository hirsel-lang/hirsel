extern fn hirsel_core_host_udp_try_recv(ctx: u64, key: u64, buf: u64, packets: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_udp_recv(ctx: u64, key: u64, buf: u64, packets: u64, kind: u8, clock: u64, at: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_udp_open(ctx: u64, net: u64, v6: bool, opts: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_net_local_addr(ctx: u64, key: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_net_peer_addr(ctx: u64, key: u64, site: u64) -> AddrReply noalloc
extern fn hirsel_core_secret_narrow(ctx: u64, id: u64, to: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_hmac_sha256(ctx: u64, id: u64, data: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_verify_hmac_sha256(ctx: u64, id: u64, data: u64, tag: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_hmac_sha384(ctx: u64, id: u64, data: u64, out: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_secret_verify_hmac_sha384(ctx: u64, id: u64, data: u64, tag: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_port_fill(ctx: u64, served: u64, id: u64, buf: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_sleep_until(ctx: u64, clock: u64, at: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_host_sleep_until_wall(ctx: u64, clock: u64, at: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_clock_set_wall(ctx: u64, hand: u64, wall: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_clock_idle(ctx: u64, hand: u64, site: u64) -> Reply noalloc
extern fn hirsel_core_process_query(ctx: u64, op: u8, id: u64, buf: u64, site: u64) -> Reply noalloc
