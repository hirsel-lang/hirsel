type MemoryTrace {
    next_sample: u64,
    lost: u64,
    allocations: u64,
    frees: u64,
    frames: u64,
    high: u64,
    pushes: u64,
    pops: u64,
    suspensions: u64,
    sampling: u64,
    blocks: u64
}

@private_kernel
fn memory_state(ks: u64) -> u64 noalloc {
    ks + rt.offset_of(KernelState, memory)
}

// The block index has its own mapping, so KernelState still fits on a stack.
// The allocator stream lock is held here. A refused mapping stops the process
// without taking that lock.
@private_kernel
fn memory_blocks(s: u64) -> u64 noalloc {
    let slot = s + rt.offset_of(MemoryTrace, blocks)
    let mut base = rt.load64(slot)
    if base == 0 {
        base = pages(2097152)
        rt.store64(slot, base)
    }
    base
}

@private_kernel
fn memory_write(tag: u64, address: u64, size: u64, value: u64) noalloc {
    let rec = rt.stack_alloc(40, 8)
    rt.store64(rec, host_nanos(alloc_trace_clock()))
    rt.store64(rec + 8, address)
    rt.store64(rec + 16, size)
    rt.store64(rec + 24, tag)
    rt.store64(rec + 32, value)
    let mut off = 0
    while off < 40 {
        let n = alloc_trace_write(rec + off, 40 - off)
        if rt.sys_errno(n) != 4 {
            if rt.sys_errno(n) != 0 || n == 0 {
                stop(74)
            }
            off = off + n
        }
    }
}

@private_kernel
fn memory_frame(p: u64, tag: u64) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        let mutex = ks + rt.offset_of(KernelState, alloc_trace_lock)
        lock(mutex)
        let m = rt.borrow_mut(MemoryTrace, memory_state(ks))
        if tag == 263 {
            m.pops = m.pops + 1
            m.frames = m.frames - 1
        } else {
            if tag == 264 {
                m.suspensions = m.suspensions + 1
            }
            m.pushes = m.pushes + 1
            m.frames = m.frames + 1
            if m.frames > m.high {
                m.high = m.frames
            }
        }
        memory_write(tag, p, 48, rt.load64(p))
        unlock(mutex)
    }
}

@private_kernel
fn memory_charge(ctx: u64) noalloc {
    if ctx == rt.load64(ctx + 344) {
        let ks = alloc_trace_state()
        if ks != 0 {
            alloc_trace_emit(ks, ctx, root_charge(ctx), 259, rt.load64(ctx + 544))
        }
    }
}

@private_kernel
fn memory_payer(p: u64) noalloc {
    if rt.load64(p + 24) == 0 && rt.load64(p + 56) == 0 {
        memory_charge(rt.load64(p + 40))
    }
}

@private_kernel
fn memory_refused(p: u64, n: u64, available: u64, overflow: bool) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        alloc_trace_emit(
            ks,
            p,
            if overflow {
                0xffffffffffffffff
            } else {
                n
            },
            261,
            available,
        )
    }
}

@private_kernel
fn memory_slack(r: u64, obs: u64, added: u64, used: u64) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        if obs == 0 {
            rt.store64(r + 96, rt.load64(r + 96) + added - used)
        }
        alloc_trace_emit(ks, r, added, 260, used)
    }
}

const statm_path: Inline[u64, 3] = [0x65732f636f72702f, 0x6d746174732f666c, 0]

@private_kernel
fn memory_rss() -> u64 noalloc {
    let fd = rt.syscall(257, 0 - 100, rt.global(statm_path), 0x80000, 0)
    let mut rss = 0xffffffffffffffff
    if rt.sys_errno(fd) == 0 {
        let b = rt.stack_alloc(128, 8)
        let n = rt.syscall(0, fd, b, 128)
        let closed = rt.syscall(3, fd)
        if n <= 128 {
            let mut i = 0
            while i < n && rt.load8(b + i) != 32 {
                i = i + 1
            }
            let start = i + 1
            i = start
            let mut count = 0
            while i < n && rt.load8(b + i) >= 48 && rt.load8(b + i) <= 57 {
                count = count * 10 + rt.load8(b + i) - 48
                i = i + 1
            }
            if i > start && i < n && rt.load8(b + i) == 32 {
                rss = count * 4096
            }
        }
    }
    rss
}

// Count only the intersection of resident pages with the aligned payload.
@private_kernel
fn memory_resident(base: u64) -> u64 noalloc {
    let vec = rt.stack_alloc(256, 8)
    let mut total = 0
    let mut i = 0
    while i < 65536 && total != 0xffffffffffffffff {
        let p = rt.load64(base + i * 16)
        if p > 1 {
            let end = p + rt.load64(base + i * 16 + 8)
            let mut page = p & 0xfffffffffffff000
            while page < end {
                let left = end - page
                let n = if left > 1048576 {
                    1048576
                } else {
                    left
                }
                if rt.syscall(27, page, n, vec) != 0 {
                    total = 0xffffffffffffffff
                    page = end
                } else {
                    let mut j = 0
                    while j * 4096 < n {
                        if (rt.load8(vec + j) & 1) != 0 {
                            let lo = page + j * 4096
                            let hi = lo + 4096
                            let from = if lo < p {
                                p
                            } else {
                                lo
                            }
                            let to = if hi > end {
                                end
                            } else {
                                hi
                            }
                            total = total + (to - from)
                        }
                        j = j + 1
                    }
                    page = page + n
                }
            }
        }
        i = i + 1
    }
    total
}

@private_kernel
fn memory_sample(ks: u64) noalloc {
    let mutex = ks + rt.offset_of(KernelState, alloc_trace_lock)
    let s = memory_state(ks)
    let m = rt.borrow_mut(MemoryTrace, s)
    if m.sampling == 0 {
        m.sampling = 1
        let adds = m.allocations
        let drops = m.frees
        let base = memory_blocks(s)
        let snapshot = base + 1048576
        let valid = m.lost == 0
        if valid {
            rt.copy(snapshot, base, 1048576)
        }
        unlock(mutex)
        let mut resident = if valid {
            memory_resident(snapshot)
        } else {
            0xffffffffffffffff
        }
        let usage = rt.stack_alloc(144, 8)
        let high = if rt.syscall(98, 0, usage) == 0 {
            rt.load64(usage + 32) * 1024
        } else {
            0xffffffffffffffff
        }
        let rss = memory_rss()
        lock(mutex)
        // A mapping may have been released and reused during mincore.
        if adds != m.allocations || drops != m.frees {
            resident = 0xffffffffffffffff
        }
        memory_write(265, rss, resident, high)
        m.next_sample = host_nanos(alloc_trace_clock()) + 10000000
        m.sampling = 0
    }
}

@private_kernel
fn memory_slot(s: u64, p: u64, create: bool) -> u64 noalloc {
    let base = memory_blocks(s)
    let first = ((p >> 3) * 0x9e3779b97f4a7c15) >> 48
    let mut i = 0
    let mut found = 0
    while i < 128 && found == 0 {
        let slot = base + ((first + i) & 65535) * 16
        let key = rt.load64(slot)
        if key == p || (create && key <= 1) {
            found = slot
        }
        if key == 0 {
            i = 128
        }
        i = i + 1
    }
    found
}

// The stream lock serializes the live index and each sample snapshot.
@private_kernel
fn memory_add(ks: u64, p: u64, n: u64, ts: u64) noalloc {
    let s = memory_state(ks)
    let m = rt.borrow_mut(MemoryTrace, s)
    m.allocations = m.allocations + 1
    let slot = memory_slot(s, p, true)
    if slot == 0 {
        m.lost = m.lost + 1
    } else {
        rt.store64(slot, p)
        rt.store64(slot + 8, n)
    }
    if ts >= m.next_sample || n >= 262144 {
        memory_sample(ks)
    }
}

@private_kernel
fn memory_remove(ks: u64, p: u64) noalloc {
    let s = memory_state(ks)
    let m = rt.borrow_mut(MemoryTrace, s)
    m.frees = m.frees + 1
    let slot = memory_slot(s, p, false)
    if slot != 0 {
        if rt.load64(slot + 8) >= 262144 || host_nanos(alloc_trace_clock()) >= m.next_sample {
            memory_sample(ks)
        }
        rt.store64(slot, 1)
    }
}

@private_kernel
fn memory_begin(ctx: u64) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        alloc_trace_emit(ks, rt.load64(ctx), rt.load64(rt.load64(ctx)), 258, 2)
    }
}

@private_kernel
fn memory_end(ctx: u64) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        let mutex = ks + rt.offset_of(KernelState, alloc_trace_lock)
        lock(mutex)
        let m = rt.borrow(MemoryTrace, memory_state(ks))
        memory_sample(ks)
        memory_write(266, m.allocations, m.frees, m.lost)
        memory_write(267, m.pushes, m.pops, m.high * 48)
        memory_write(268, rt.load64(ctx), m.suspensions, rt.load64(ctx + 544))
        unlock(mutex)
    }
}

@private_kernel
fn memory_limit(p: u64, n: u64, tag: u64) noalloc {
    let ks = alloc_trace_state()
    if ks != 0 {
        alloc_trace_emit(ks, p, n, tag, rt.load64(p + 56))
    }
}

@private_kernel
fn memory_budget(ctx: u64, p: u64, available: u64) noalloc {
    if p != rt.load64(ctx + 408) {
        memory_limit(p, available, 271)
    }
}

// Plain entry reports the standard default through runtime.root_limit(), but
// without an explicit root limit its byte-limit word starts at zero used.
@private_kernel
fn memory_plain_entry(ctx: u64) -> bool noalloc {
    let config = rt.load64(ctx + 160)
    let plain = config != 0 && rt.load64(config) == 0
    if plain {
        rt.store64(config, 67108864)
        rt.store64(rt.load64(ctx), 0xffffffffffffffff)
    }
    plain
}
