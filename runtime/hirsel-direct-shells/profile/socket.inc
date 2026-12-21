extern fn hirsel_core_trace_socket(ctx: u64, event: u64, value: u64, site: u64, tag: u64, code: u64, status: u64) noalloc

@private_kernel
fn trace_io(ctx: u64, event: u64, value: u64, site: u64) noalloc {
    c_void.hirsel_core_trace_socket(ctx, event, value, site, 0, 0, 0)
}

@private_kernel
fn trace_complete(ctx: u64, n: u64, answer: Outcome) noalloc {
    c_void.hirsel_core_trace_socket(ctx, 11, n, 0, rt.u64(answer.kind), answer.error & 0xffffffff, rt.u64(answer.status))
}

@private_kernel
fn trace_sent(ctx: u64, rows: u64, sent: u64, answer: Outcome) noalloc {
    let mut i = 0
    let mut n = 0
    while i < sent {
        n = n + rt.load64(rows + 48 * i + 16)
        i = i + 1
    }
    if sent == 0 {
        trace_complete(ctx, n, answer)
    } else {
        trace_complete(ctx, n, result(sent, 0, sent))
    }
}
