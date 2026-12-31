struct Outcome { value: u64, error: u64, written: u64, status: u8, kind: u8 }
extern fn hirsel_core_host_clock(ctx: u64, op: u8, id: u64, operand: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_os_run(input: u64, names: u64, entry: fn(u64, u64, u64) -> u8 nowait) -> u8 noalloc

@private_kernel
fn sample_time(ctx: u64, cfg: u64, out: u64) -> u8 noalloc {
    let a = c.hirsel_core_host_clock(ctx, 11u8, rt.load64(rt.load64(cfg + 24)), 0, 0u8, 1)
    let b = c.hirsel_core_host_clock(ctx, 11u8, rt.load64(rt.load64(cfg + 24)), 0, 0u8, 2)
    rt.store8(out, 2)
    rt.store8(out + 1, if a.value != 0 && b.value >= a.value && a.error == 0 && b.error == 0 { 8 } else { 9 })
    0u8
}

@private_kernel
pub fn hirsel_core_record_time(argc: u64, argv: u64) -> u8 noalloc {
    let os = rt.stack_alloc(480, 8)
    rt.zero(os, 480)
    rt.store64(os, 67108864)
    rt.store64(os + 40, (1 << 58) | 4)
    rt.store32(os + 48, 1)
    rt.store32(os + 52, 2)
    rt.store64(os + 56, os + 320)
    rt.store64(os + 64, 1)
    rt.store64(os + 88, os + 456)
    rt.store64(os + 96, 24)
    rt.store64(os + 456, 0x752d34365f363878)
    rt.store64(os + 464, 0x6c2d6e776f6e6b6e)
    rt.store64(os + 472, 0x756e672d78756e69)
    rt.store64(os + 312, os + 336)
    rt.store64(os + 320, 2)
    rt.store64(os + 336, 0x3633303043455248)
    rt.store64(os + 344, os + 448)
    rt.store64(os + 384, 0xddddeeeeffff)
    rt.store64(os + 416, 0x6b636f6c63)
    rt.store64(os + 448, if argc > 1 { argv } else { argv - 8 })
    c.hirsel_core_os_run(os, 0, sample_time)
}
