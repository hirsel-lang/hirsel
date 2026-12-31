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
extern fn hirsel_core_code_header(code: u64, revision: bool) -> u64 noalloc
extern fn hirsel_core_code_identity(code: u64, out: u64) noalloc
extern fn hirsel_core_code_revision(code: u64, out: u64) -> u8 noalloc

// PACK-15 passes only machine words. Both Linux ABIs ignore the unused
// trailing words. Keep register-only calls off the outgoing stack path.
struct CodeEntry { run: fn(u64, u64, u64, u64, u64, u64) -> u8 nowait }
struct WideCodeEntry {
    run: fn(
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64,
        u64, u64, u64, u64, u64, u64, u64, u64
    ) -> u8 nowait
}

@private_kernel
fn invoke_code(ctx: u64, handle: u64, args: u64) -> u8 noalloc {
    let entry = rt.stack_alloc(8, 8)
    rt.store64(entry, handle + rt.load64(handle))
    if rt.load64(args) <= 4 {
        rt.borrow(CodeEntry, entry).run(ctx, rt.load64(args + 8), rt.load64(args + 16),
            rt.load64(args + 24), rt.load64(args + 32), rt.load64(args + 40))
    } else {
        rt.borrow(WideCodeEntry, entry).run(
            ctx, rt.load64(args + 8), rt.load64(args + 16), rt.load64(args + 24),
            rt.load64(args + 32), rt.load64(args + 40), rt.load64(args + 48), rt.load64(args + 56),
            rt.load64(args + 64), rt.load64(args + 72), rt.load64(args + 80), rt.load64(args + 88),
            rt.load64(args + 96), rt.load64(args + 104), rt.load64(args + 112), rt.load64(args + 120),
            rt.load64(args + 128), rt.load64(args + 136), rt.load64(args + 144), rt.load64(args + 152),
            rt.load64(args + 160), rt.load64(args + 168), rt.load64(args + 176), rt.load64(args + 184),
            rt.load64(args + 192), rt.load64(args + 200), rt.load64(args + 208), rt.load64(args + 216),
            rt.load64(args + 224), rt.load64(args + 232), rt.load64(args + 240), rt.load64(args + 248),
            rt.load64(args + 256), rt.load64(args + 264), rt.load64(args + 272), rt.load64(args + 280),
            rt.load64(args + 288), rt.load64(args + 296), rt.load64(args + 304), rt.load64(args + 312),
            rt.load64(args + 320), rt.load64(args + 328), rt.load64(args + 336), rt.load64(args + 344),
            rt.load64(args + 352), rt.load64(args + 360), rt.load64(args + 368), rt.load64(args + 376),
            rt.load64(args + 384), rt.load64(args + 392), rt.load64(args + 400), rt.load64(args + 408),
            rt.load64(args + 416), rt.load64(args + 424), rt.load64(args + 432), rt.load64(args + 440),
            rt.load64(args + 448), rt.load64(args + 456), rt.load64(args + 464), rt.load64(args + 472),
            rt.load64(args + 480), rt.load64(args + 488), rt.load64(args + 496), rt.load64(args + 504)
        )
    }
}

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
        if value == 0 {
            let code = rt.load64(operand + 32)
            c_void.hirsel_core_code_identity(code, c.hirsel_core_code_header(code, false))
            let present = c.hirsel_core_code_revision(code, c.hirsel_core_code_header(code, true))
        }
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
    } else if mode == 97u8 || mode == 98u8 {
        value = c.hirsel_core_code_header(handle, mode == 98u8)
    } else if mode == 99u8 {
        c_void.hirsel_core_code_drop(handle)
    } else if mode == 100u8 {
        c_void.hirsel_core_code_slot_drop(handle)
    }
    if mode == 101u8 {
        Outcome(value: 0, error: 0, written: 0, status: invoke_code(ctx, handle, operand), kind: 0u8)
    } else {
        result(value, 0, 0)
    }
}
