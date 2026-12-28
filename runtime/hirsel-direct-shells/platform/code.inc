extern fn hirsel_core_code_belongs(pool: u64, code: u64) -> bool noalloc
extern fn hirsel_core_code_admit(pool: u64, request: u64) -> u64 noalloc
extern fn hirsel_core_code_pool(name: u64, length: u64) -> u64 noalloc
extern fn hirsel_core_code_load(pool: u64, key: u64, entry: u64, signature: u64, waits: u8, out: u64, word: u64, data: u64) -> u8 noalloc
extern fn hirsel_core_code_share(code: u64) -> u64 noalloc
extern fn hirsel_core_code_drop(code: u64) noalloc
extern fn hirsel_core_code_slot_new(loader: u64) -> u64 noalloc
extern fn hirsel_core_code_activate(slot: u64, version: u64, code: u64, out: u64) -> u8 noalloc
extern fn hirsel_core_code_dispatch_begin(slot: u64, token: u64) -> u64 noalloc
extern fn hirsel_core_code_dispatch_end(token: u64) noalloc
extern fn hirsel_core_code_slot_drop(slot: u64) noalloc
extern fn hirsel_core_code_identity(code: u64, out: u64) noalloc
extern fn hirsel_core_code_revision(code: u64, out: u64) -> u8 noalloc

@private_kernel
fn code_operation(ctx: u64, handle: u64, operand: u64, mode: u8) -> Outcome noalloc {
    let mut value = 0
    if mode == 87u8 {
        value = if c.hirsel_core_code_belongs(handle, operand) { 1 } else { 0 }
    } else if mode == 88u8 {
        value = c.hirsel_core_code_admit(handle, operand)
    } else if mode == 89u8 {
        value = c.hirsel_core_code_pool(handle, operand)
    } else if mode == 90u8 {
        value = ctx
    } else if mode == 91u8 {
        value = rt.u64(c.hirsel_core_code_load(handle, rt.load64(operand), rt.load64(operand + 8),
            rt.load64(operand + 16), rt.u8(rt.load64(operand + 24)), operand + 32, 0, 0))
    } else if mode == 92u8 {
        value = c.hirsel_core_code_share(handle)
    } else if mode == 93u8 {
        value = c.hirsel_core_code_slot_new(handle)
    } else if mode == 94u8 {
        value = rt.u64(c.hirsel_core_code_activate(handle, rt.load64(operand), rt.load64(operand + 8), operand + 16))
    } else if mode == 95u8 {
        value = c.hirsel_core_code_dispatch_begin(handle, operand)
    } else if mode == 96u8 {
        c_void.hirsel_core_code_dispatch_end(handle)
    } else if mode == 97u8 {
        c_void.hirsel_core_code_identity(handle, operand)
    } else if mode == 98u8 {
        value = rt.u64(c.hirsel_core_code_revision(handle, operand))
    } else if mode == 99u8 {
        c_void.hirsel_core_code_drop(handle)
    } else if mode == 100u8 {
        c_void.hirsel_core_code_slot_drop(handle)
    }
    result(value, 0, 0)
}
