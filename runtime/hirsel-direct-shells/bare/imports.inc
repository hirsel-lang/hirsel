struct Process { outcome: Outcome, input: u64, output: u64, err: u64 }
struct StatOutcome { outcome: Outcome, inode: u64 }
extern fn hirsel_core_served_restrict(ctx: u64, id: u64, bits: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_serve(ctx: u64, handle: u64, kind: u64, words: u64, payload: u64, reply: u64, clock: u64, deadline: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_kernel_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_telemetry_io(handle: u64, args: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_resource_io(ctx: u64, handle: u64, args: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_dest_id() -> u64 noalloc
extern fn hirsel_core_mldsa65_keygen(seed: u64, pk: u64, sk: u64) noalloc
extern fn hirsel_core_mldsa65_sign_ctx(sk: u64, rnd: u64, msg: u64, n: u64, ctx: u64, len: u64, sig: u64) -> u64 noalloc
extern fn hirsel_core_mldsa65_verify_ctx(pk: u64, msg: u64, n: u64, ctx: u64, len: u64, sig: u64, size: u64) -> u64 noalloc
extern fn hirsel_core_mlkem768_keygen(seed: u64, ek: u64, dk: u64) noalloc
extern fn hirsel_core_mlkem768_encaps(ek: u64, m: u64, cipher: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_mlkem768_decaps(dk: u64, cipher: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_mlkem1024_keygen(seed: u64, ek: u64, dk: u64) noalloc
extern fn hirsel_core_mlkem1024_encaps(ek: u64, m: u64, cipher: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_mlkem1024_decaps(dk: u64, cipher: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_alloc_admitted(ctx: u64, payer: u64, n: u64, align: u64, kind: u8) -> u64 noalloc
extern fn hirsel_core_channel_sender(p: u64) -> u64 noalloc
extern fn hirsel_core_sender_drop(p: u64) noalloc
extern fn hirsel_core_shared_note(channel: u64, note: u64) -> bool noalloc
extern fn hirsel_core_shared_local(ctx: u64, op: u64, p: u64, room: u64) -> u64 noalloc
extern fn hirsel_core_reactor_tcp_info(fd: u64, data: u64) -> u64 noalloc
struct RequestRow { next: u64, id: u64, words: Inline[u64,11], data: u64, length: u64, dst: u64, room: u64, written: u64, reply: u64, secret: u64, completion: u64 }
extern fn hirsel_core_shared_request(ctx: u64, port: u64, at: u64, withdraw: bool) -> bool noalloc
struct Growth { first: u64, second: u64 }
extern fn hirsel_core_grow_small_bytes(ctx: u64, buf: u64, capacity: u64, charge: u64, moved: u64, refund: u64) -> Growth noalloc
