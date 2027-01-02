extern fn hirsel_core_write_memory_report(path: u64) -> u8 noalloc
extern fn hirsel_core_run_with_foreign(config: u64, entry: fn(u64, u64, u64) -> u8 nowait, waits: bool) -> u8 noalloc
extern fn hirsel_core_run_counted(config: u64, entry: fn(u64, u64, u64) -> u8 nowait, counter: u64) -> u8 noalloc
extern fn hirsel_core_run(config: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc
extern fn hirsel_core_run_unthreaded(config: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc
extern fn hirsel_core_poll_cancel(ctx: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_cancel_visible(ctx: u64) -> u8 noalloc
extern fn hirsel_core_io_wait(ctx: u64, fd: u64, action: u64, clock: u64, deadline: u64, group: u64, outside: bool) -> u64 noalloc
extern fn hirsel_core_before_block(ctx: u64) noalloc
extern fn hirsel_core_io_unused(ctx: u64, key: u64, action: u64) noalloc
extern fn hirsel_core_io_closed(ctx: u64, row: u64) noalloc
extern fn hirsel_core_direct_yield(ctx: u64) -> bool noalloc
extern fn hirsel_core_raise_builtin(ctx: u64, kind: u8, site: u64) noalloc
extern fn hirsel_core_clock_due(ctx: u64, handle: u64, at: u64) -> u8 noalloc
extern fn hirsel_core_virtual_clock(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_reload_open() -> bool noalloc
extern fn hirsel_core_reload_close() noalloc
extern fn hirsel_core_launch_setting(settings: u64, p: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_launch_arguments(config: u64, argv: u64, argc: u64) -> bool noalloc
extern fn hirsel_core_host_nofile_raise() noalloc
extern fn hirsel_core_host_nofile_started() -> u64 noalloc
extern fn hirsel_core_host_nofile() -> u64 noalloc
extern fn calloc(n: u64, width: u64) -> u64 noalloc
extern fn free(p: u64) noalloc
extern fn open(path: u64, flags: i32) -> i32 noalloc
extern fn lseek(fd: i32, offset: i64, base: i32) -> i64 noalloc
extern fn hirsel_core_alloc(ctx: u64, reserved: u64, n: u64, align: u64, charge: u64, overflow: bool, kind: u8) -> Allocation noalloc
extern fn hirsel_core_free(p: u64, charge: u64) noalloc
extern fn hirsel_core_refunds_drain(ctx: u64) noalloc
extern fn hirsel_core_work_steps(ctx: u64, units: u64, shift: u64, weight: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_stack_out(ctx: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_run_ended(ctx: u64) -> bool noalloc
extern fn hirsel_core_net_scopes(ctx: u64) -> u64 noalloc
extern fn hirsel_core_raise_capacity(ctx: u64, site: u64, requested: u64, available: u64) noalloc

// A sync returns zero or a negative errno. Positive one is cancellation before issue.
extern fn hirsel_core_sync_wait(ctx: u64, invoke: fn(u64) -> u64 nowait, arg: u64, site: u64) -> u64 noalloc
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
extern fn hirsel_core_prompt_line(ctx: u64, line: u64, clock: u64, at: u64, site: u64) -> Outcome noalloc
extern fn _exit(status: i32) noalloc
extern fn hirsel_core_link_park(ctx: u64, word: u64, deadline: u64) noalloc
extern fn hirsel_core_link_wake(ctx: u64, word: u64) noalloc
extern fn hirsel_core_place_links(ctx: u64, size: u64) -> u64 noalloc
extern fn hirsel_core_serving_issued(ctx: u64, entry: u64) -> bool noalloc
extern fn hirsel_core_serving_admit(ctx: u64, entry: u64, rights: u64, fields: u64, length: u64, allowance: u64) -> bool noalloc
extern fn hirsel_core_place_tail(ctx: u64, handle: u64, fd: u64, base: u64, n: u64, dst: u64, mask: u64) -> u64 noalloc
extern fn hirsel_core_test_reactor(ctx: u64, report: u64) -> bool noalloc
extern fn inet_ntop(family: i32, address: u64, text: u64, size: u32) -> u64 noalloc

extern fn hirsel_core_host_wait_until(ctx: u64, handle: u64, at: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_cores_io(ctx: u64, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_served_cell(ctx: u64, kind: u64, n: u64, size: u64) -> Outcome noalloc
extern fn hirsel_core_served_restrict(ctx: u64, id: u64, bits: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_serve(ctx: u64, handle: u64, kind: u64, words: u64, payload: u64, reply: u64, clock: u64, deadline: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_bindings_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_kernel_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_output_write(ctx: u64, fd: u64, data: u64, n: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_output_take(ctx: u64, fd: u64, deadline: u64) -> u64 noalloc
extern fn hirsel_core_output_send(ctx: u64, fd: u64, data: u64, n: u64, deadline: u64) -> Outcome noalloc
extern fn hirsel_core_output_pass(ctx: u64, fd: u64) noalloc
extern fn hirsel_core_telemetry_io(handle: u64, args: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_pool_io(ctx: u64, p: u64, data: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_completion_io(ctx: u64, mode: u8, args: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_resource_io(ctx: u64, handle: u64, args: u64, mode: u8) -> Outcome noalloc
extern fn hirsel_core_site_text(ctx: u64, path: u64, suffix: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_dest_id() -> u64 noalloc
extern fn hirsel_core_mldsa65_keygen(seed: u64, pk: u64, sk: u64) noalloc
extern fn hirsel_core_mldsa65_sign_ctx(sk: u64, rnd: u64, msg: u64, n: u64, ctx: u64, len: u64, sig: u64) -> u64 noalloc
extern fn hirsel_core_mldsa65_verify_ctx(pk: u64, msg: u64, n: u64, ctx: u64, len: u64, sig: u64, size: u64) -> u64 noalloc
extern fn hirsel_core_mlkem_exchange(step: u64, k: u64, a: u64, b: u64, d: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_alloc_admitted(ctx: u64, payer: u64, n: u64, align: u64, kind: u8) -> u64 noalloc
extern fn hirsel_core_refund(payer: u64, n: u64) noalloc
extern fn hirsel_core_frame_admit(ctx: u64, charge: u64, overflow: bool) -> Allocation noalloc
extern fn hirsel_core_frame_refund(ctx: u64, n: u64) noalloc
extern fn hirsel_core_channel_sender(p: u64) -> u64 noalloc
extern fn hirsel_core_channel_kind(p: u64) -> u8 noalloc
extern fn hirsel_core_sender_drop(p: u64) noalloc
extern fn hirsel_core_shared_note(channel: u64, note: u64) -> bool noalloc
extern fn hirsel_core_shared_local(ctx: u64, op: u64, p: u64, room: u64) -> u64 noalloc
extern fn hirsel_core_reactor_tcp_info(fd: u64, data: u64) -> u64 noalloc
extern fn hirsel_core_shared_take(ctx: u64, head: u64) -> u64 noalloc
extern fn hirsel_core_shared_request(ctx: u64, port: u64, at: u64, withdraw: bool) -> bool noalloc
extern fn hirsel_core_port_reclaim(ctx: u64, port: u64) noalloc
extern fn hirsel_core_grow_small_bytes(ctx: u64, buf: u64, capacity: u64, charge: u64, moved: u64, refund: u64) -> Growth noalloc

extern fn hirsel_core_host_exec_ready() -> u64 noalloc
extern fn hirsel_core_provide_exec(ctx: u64, n: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_call_secret(ctx: u64, id: u64, i: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_process_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_provide_random_tape(ctx: u64, src: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_test_io_probe(ctx: u64, op: u64, site: u64) -> bool noalloc
extern fn hirsel_core_map_file(fd: u64, at: u64, n: u64) -> u64 noalloc
extern fn hirsel_core_unmap_file(p: u64, n: u64) noalloc
extern fn hirsel_core_advise_map(p: u64, n: u64, advice: u64) -> u64 noalloc
extern fn hirsel_core_mapped_copy(dst: u64, src: u64, n: u64, base: u64, span: u64) -> bool noalloc
extern fn hirsel_core_test_clock(ctx: u64, op: u8, dst: u64) -> bool noalloc
extern fn hirsel_core_io_take(ctx: u64, inbox: u64, refresh: bool, wake: bool) -> u64 noalloc
extern fn hirsel_core_group_wake(group: u64) noalloc
extern fn hirsel_core_group_arm(group: u64) noalloc
extern fn hirsel_core_group_close(group: u64) noalloc
extern fn hirsel_core_aes_mode() -> u64 noalloc
extern fn hirsel_core_field_mode() -> u64 noalloc
extern fn hirsel_core_secret_forget(depth: u64) noalloc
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

extern fn hirsel_core_process_query(ctx: u64, op: u8, id: u64, buf: u64, site: u64) -> Outcome noalloc
