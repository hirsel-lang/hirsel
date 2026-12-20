struct Process { outcome: Outcome, input: u64, output: u64, err: u64 }
struct StatOutcome { outcome: Outcome, inode: u64 }
extern fn hirsel_core_served_restrict(ctx: u64, id: u64, bits: u64, site: u64) -> Outcome noalloc
extern fn hirsel_core_serve(ctx: u64, handle: u64, kind: u64, words: u64, payload: u64, reply: u64, clock: u64, deadline: u64, site: u64) -> u8 noalloc
extern fn hirsel_core_kernel_io(ctx: u64, op: u8, handle: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_dest_id() -> u64 noalloc
extern fn hirsel_core_mlkem768_keygen(seed: u64, ek: u64, dk: u64) noalloc
extern fn hirsel_core_mlkem768_encaps(ek: u64, m: u64, cipher: u64, key: u64) -> u64 noalloc
extern fn hirsel_core_mlkem768_decaps(dk: u64, cipher: u64, key: u64) -> u64 noalloc
