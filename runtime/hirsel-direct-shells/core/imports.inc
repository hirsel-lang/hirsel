struct DirectContext {
    payer: u64,
    scratch: u64,
    step_window: u64,
    stack_limit: u64,
    entropy: Inline[u64, 2],
    reserved_48: Inline[u64, 2],
    map_hash_key: Inline[u64, 4],
    map_strong_key: Inline[u64, 4],
    drain_state: u64,
    check_frame: u64,
    limit_depth: u64,
    block_observer: u64,
    config: u64,
    worker_count: u64,
    cancel_flag: u32,
    root_signal: u32,
    finalizer_state: u64,
    slab: u64,
    causes: u64,
    start_charge: u64,
    reserve: u64,
    step_account: u64,
    task: u64,
    queue: u64,
    pool: u64,
    lent_frames: u64,
    worker_index: u64,
    local_queue: Inline[u64, 3],
    cores_splits: u64,
    owns_pool: u64,
    glue_depth: u64,
    glue_stack: u64,
    frame_record: u64,
    providers: u64,
    root: u64,
    providers_lock: u64,
    refund_flag: u64,
    stack_reserve: u64,
    root_entry: u64,
    root_out: u64,
    root_sp: u64,
    root_status: u64,
    root_payer: u64,
    fast_scratch: u64,
    sweep: Inline[u64, 6],
    test_run: u64,
    step_observer: u64,
    step_tail: u64,
    foreign: Inline[u64, 3],
    unit_root: u64,
    reserved_528: u64,
    contained_task: u64,
    charge: Inline[u64, 4],
    activity: u64,
    mark_cancel: u64,
    shared_sets: u64
}

extern fn hirsel_core_mutex_lock(p: u64) noalloc
extern fn hirsel_core_mutex_unlock(p: u64) noalloc
extern fn hirsel_core_alloc_admitted(ctx: u64, payer: u64, n: u64, a: u64, kind: u8) -> u64 noalloc
extern fn hirsel_core_secret_share(ctx: u64, id: u64) -> u64 noalloc
extern fn hirsel_core_served_cell(ctx: u64, kind: u64, n: u64, size: u64) -> Outcome noalloc
extern fn hirsel_core_raise_capacity(ctx: u64, site: u64, requested: u64, available: u64) noalloc
extern fn hirsel_core_raise_string(ctx: u64, site: u64, data: u64, len: u64, capacity: u64) noalloc
extern fn hirsel_core_tls_check_hello(dst: u64, n: u64, written: u64) -> bool noalloc
extern fn hirsel_core_tls_check_verified(ctx: u64, fields: u64, n: u64) -> bool noalloc
extern fn hirsel_core_cancel_visible(ctx: u64) -> u8 noalloc
extern fn hirsel_core_call_wake(waiter: u64, word: u64) noalloc
extern fn hirsel_core_index_get(slot: u64, key: u64, owner: u64) -> u64 noalloc
extern fn hirsel_core_index_lock(slot: u64, mutex: u64, extra: u64) noalloc
extern fn hirsel_core_index_push(slot: u64, head: u64, node: u64, owner: u64) noalloc
extern fn hirsel_core_index_unlink(slot: u64, link: u64) noalloc
extern fn hirsel_core_call_index(ctx: u64) -> u64 noalloc
extern fn hirsel_core_provider_locked(ctx: u64, handle: u64) -> u64 noalloc
