struct Outcome { value: u64, error: u64, written: u64, status: u8, kind: u8 }
extern fn hirsel_core_host_io(ctx: u64, op: u8, id: u64, carrier: u64, mode: u8, site: u64) -> Outcome noalloc
extern fn hirsel_core_os_run_recording(input: u64, names: u64, sources: u64, entry: fn(u64, u64, u64) -> u8 nowait, identity: u64, revision: u64, build: u64) -> u8 noalloc
extern fn hirsel_core_os_replay(input: u64, names: u64, sources: u64, entry: fn(u64, u64, u64) -> u8 nowait, path: u64, mode: u64, identity: u64, revision: u64, build: u64, descriptors: u64, spawns: u64) -> u8 noalloc

@private_kernel
fn write_output(ctx: u64, cfg: u64, out: u64) -> u8 noalloc {
    let line = [0x0a3234]
    let buf = [rt.ptr(line), 3, 3]
    let result = c.hirsel_core_host_io(ctx, 12u8, rt.load64(rt.load64(cfg + 24)), rt.ptr(buf), 0u8, 1)
    rt.store8(out, 2)
    rt.store8(
        out + 1,
        if result.status == 0u8 && result.error == 0 && result.written == 3 {
            8
        } else {
            9
        },
    )
    0u8
}

@private_kernel
pub fn hirsel_core_record_output(argc: u64, argv: u64) -> u8 noalloc {
    let cfg = rt.stack_alloc(416, 8)
    rt.zero(cfg, 416)
    rt.store64(cfg, 65536)
    rt.store64(cfg + 40, 16)
    rt.store32(cfg + 48, 1)
    rt.store64(cfg + 56, cfg + 320)
    rt.store64(cfg + 64, 1)
    rt.store64(cfg + 320, 4)
    rt.store64(cfg + 336, 0x74757074756f)
    if argc == 1 {
        c.hirsel_core_os_run_recording(cfg, 0, 0, write_output, cfg + 336, cfg + 344, cfg + 376)
    } else {
        c.hirsel_core_os_replay(
            cfg,
            0,
            0,
            write_output,
            rt.load64(argv + 8),
            1,
            cfg + 336,
            cfg + 344,
            cfg + 376,
            0,
            0,
        )
    }
}
