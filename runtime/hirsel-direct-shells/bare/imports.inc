// A sync returns zero or a negative errno. Positive one is cancellation before issue.
extern fn hirsel_core_sync_wait(ctx: u64, invoke: fn(u64) -> u64, arg: u64, site: u64) -> u64 noalloc
extern fn hirsel_core_mutex_lock(p: u64) noalloc
extern fn hirsel_core_mutex_unlock(p: u64) noalloc
extern fn hirsel_core_memory_controls() -> bool noalloc
extern fn hirsel_core_place_ref_new(ctx: u64, provider: u64, slot: u64, claim: u64, n: u64) -> Outcome noalloc
extern fn hirsel_core_place_ref_root(ctx: u64, handle: u64, fd: u64) -> u64 noalloc
extern fn hirsel_core_place_ref_attenuate(ctx: u64, handle: u64, rights: u64, until: u64, credits: u64) -> Outcome noalloc
extern fn hirsel_core_place_ref_admit(handle: u64, need: u64, time: u64, dst: u64, bound: u64) -> u64 noalloc
extern fn hirsel_core_place_ref_release(handle: u64) noalloc
extern fn hirsel_core_place_ref_confirm(root: u64, body: u64, n: u64, time: u64) -> u64 noalloc
extern fn hirsel_core_place_request(ctx: u64, handle: u64, fd: u64, request: u64, n: u64, dst: u64) -> u64 noalloc
extern fn hirsel_core_place_reply(op: u64, body: u64, n: u64) -> bool noalloc
// One terminal line. `data` has room for 1025 bytes. `terminal` 1 reads /dev/tty and 0 fd 0.
// The capabilities and the kernel both spell this record.
struct PromptLine {
    data: u64, terminal: u64, prompt: u64, prompt_len: u64, hidden: u64
}
extern fn hirsel_core_prompt_line(ctx: u64, line: u64, clock: u64, at: u64, site: u64) -> Outcome noalloc
extern fn _exit(status: i32) noalloc
extern fn hirsel_core_link_park(ctx: u64, word: u64, deadline: u64) noalloc
extern fn hirsel_core_link_wake(ctx: u64, word: u64) noalloc
extern fn hirsel_core_place_links(ctx: u64, size: u64) -> u64 noalloc
extern fn hirsel_core_serving_admit(ctx: u64, entry: u64, rights: u64, fields: u64, length: u64, allowance: u64) -> bool noalloc
extern fn hirsel_core_place_tail(ctx: u64, handle: u64, fd: u64, base: u64, n: u64, dst: u64, mask: u64) -> u64 noalloc
extern fn hirsel_core_test_reactor(ctx: u64, report: u64) -> bool noalloc
extern fn inet_ntop(family: i32, address: u64, text: u64, size: u32) -> u64 noalloc

extern fn hirsel_core_host_wait_until(ctx: u64, handle: u64, at: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_cores_io(ctx: u64, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
struct Process { outcome: Outcome, input: u64, output: u64, err: u64 }
struct StatOutcome { outcome: Outcome, inode: u64 }
extern fn hirsel_core_served_cell(ctx: u64, kind: u64, n: u64, size: u64) -> Outcome noalloc
extern fn hirsel_core_served_restrict(ctx: u64, id: u64, bits: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_serve(ctx: u64, handle: u64, kind: u64, words: u64, payload: u64, reply: u64, clock: u64, deadline: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_bindings_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_kernel_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_telemetry_io(handle: u64, args: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_completion_io(ctx: u64, mode: u8, args: u64, site: u64) -> Outcome noalloc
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
extern fn hirsel_core_refund(payer: u64, n: u64) noalloc
extern fn hirsel_core_frame_admit(ctx: u64, charge: u64, overflow: bool) -> Allocation noalloc
extern fn hirsel_core_frame_refund(ctx: u64, n: u64) noalloc
extern fn hirsel_core_channel_sender(p: u64) -> u64 noalloc
extern fn hirsel_core_sender_drop(p: u64) noalloc
extern fn hirsel_core_shared_note(channel: u64, note: u64) -> bool noalloc
extern fn hirsel_core_shared_local(ctx: u64, op: u64, p: u64, room: u64) -> u64 noalloc
extern fn hirsel_core_reactor_tcp_info(fd: u64, data: u64) -> u64 noalloc
struct RequestRow { next: u64, id: u64, words: Inline[u64,11], data: u64, length: u64, dst: u64, room: u64, written: u64, reply: u64, secret: u64, completion: u64, prev: u64, waiter: u64, wake: u64, timer: u64, deadline: u64 }
struct SharedTicket { next: u64, prev: u64, head: u64, member: u64, unit: u64, port: u64, call: u64, embedded: bool }
extern fn hirsel_core_shared_take(ctx: u64, head: u64) -> u64 noalloc
extern fn hirsel_core_shared_request(ctx: u64, port: u64, at: u64, withdraw: bool) -> bool noalloc
extern fn hirsel_core_port_reclaim(ctx: u64, port: u64) noalloc
struct Growth { first: u64, second: u64 }
extern fn hirsel_core_grow_small_bytes(ctx: u64, buf: u64, capacity: u64, charge: u64, moved: u64, refund: u64) -> Growth noalloc

// The trusted launcher's Exec binding resolves the logical call to a pinned
// plan and a private helper session. A virtual provider can never supply an
// fd. The loader owns the borrowed cwd and plan through finish, and reaps
// the helper on disconnect. The Proc alone owns the connected endpoint.
struct ExecLoader {
    version: u64, prepare: fn(u64, u64, u64, u64) -> u64, finish: fn(u64)
}
extern fn hirsel_core_host_exec_ready() -> u64 noalloc
struct ExecPlan { channel: u32, reusable: bool, cwd: u64, body: u64, length: u64, token: u64, nofile: u64 }

// A secret record is one designation: the common header, its policy, then this
// view. The record that admitted the bytes continues with their backing, the
// caches and the bytes, and stays allocated until the last view of them drops.
struct SecretView { flags: u64, backing: u64, charge: u64, slots: PolicySlots }

// `record` names the admitting record, whose designation is the backing's id.
// `layout` is zero for Bytes.
struct SecretBacking {
    record: u64, data: u64, capacity: u64, views: u64, pins: u64, spent: u64,
    layout: Inline[u64, 4], cached: u64
}

// `target` is the descriptor (encoded as fd + 1), or the peer id at `port`.
// The high bits distinguish these handles from sockets, even across runs.
// `host` is the address of a host command's HostChild, and zero for every other record.
// A native Proc retains a partially received exit frame across withdrawals.
struct ExecResource {
    next: u64, key: u64, kind: u64, port: u64, target: u64, cached: u64,
    id: u64, have: u64, wait_error: u64, loader: u64, token: u64, frame: Inline[u64,4], host: u64,
    pool: u64
}
extern fn hirsel_core_provide_exec(ctx: u64, n: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_call_secret(ctx: u64, id: u64, i: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_process_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_provide_random_tape(ctx: u64, src: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_test_io_probe(ctx: u64, op: u64, site: u64) -> bool noalloc
extern fn hirsel_core_test_clock(ctx: u64, op: u8, dst: u64) -> bool noalloc
extern fn hirsel_core_io_take(ctx: u64, inbox: u64, refresh: bool, wake: bool) -> u64 noalloc
extern fn hirsel_core_group_wake(group: u64) noalloc
extern fn hirsel_core_group_arm(group: u64) noalloc
extern fn hirsel_core_group_close(group: u64) noalloc
struct IoMember { state: u64, tail: u64, woken: u64, ticket: u64, head: u64, group: u64, unused: Inline[u64,2] }
struct IoGroup { drain: u64, woken: u64, idle: u64, armed: u64, fired: u64, next: u64, poller: u64, fd: u64, members: u64, first: u64, ticket: Inline[u64,10], unused: Inline[u64,4] }

extern fn hirsel_core_aes_mode() -> u64 noalloc
extern fn hirsel_core_field_mode() -> u64 noalloc
extern fn hirsel_core_index_get(slot: u64, key: u64, owner: u64) -> u64 noalloc
extern fn hirsel_core_index_lock(slot: u64, mutex: u64, extra: u64) noalloc
extern fn hirsel_core_index_push(slot: u64, head: u64, node: u64, owner: u64) noalloc
extern fn hirsel_core_index_unlink(slot: u64, link: u64) noalloc
extern fn hirsel_core_index_add(slot: u64, key: u64, value: u64, owner: u64) noalloc
extern fn hirsel_core_index_remove(slot: u64, key: u64) noalloc
extern fn hirsel_core_index_clear(slot: u64) noalloc
extern fn hirsel_core_socket_index(ctx: u64) -> u64 noalloc
extern fn hirsel_core_provider_locked(ctx: u64, handle: u64) -> u64 noalloc
extern fn hirsel_core_provider_pin(ctx: u64, handle: u64) -> u64 noalloc
extern fn hirsel_core_provider_unpin(p: u64) noalloc
