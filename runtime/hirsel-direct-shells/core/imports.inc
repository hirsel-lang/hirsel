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
extern fn hirsel_core_index_add(slot: u64, key: u64, value: u64, owner: u64) noalloc
extern fn hirsel_core_index_push(slot: u64, head: u64, node: u64, owner: u64) noalloc
extern fn hirsel_core_index_unlink(slot: u64, link: u64) noalloc
extern fn hirsel_core_call_index(ctx: u64) -> u64 noalloc
extern fn hirsel_core_dir_index(ctx: u64) -> u64 noalloc
extern fn hirsel_core_provider_locked(ctx: u64, handle: u64) -> u64 noalloc
