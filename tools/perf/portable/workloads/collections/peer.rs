#![forbid(unsafe_code)]

mod sha256;

use std::time::Instant;

fn derive(seed: u64, tag: u64) -> u64 {
    let n = (seed ^ tag).wrapping_add(0x9e3779b97f4a7c15);
    let a = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let b = (a ^ (a >> 27)).wrapping_mul(0x94d049bb133111eb);
    b ^ (b >> 31)
}

fn source(n: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(n);
    let mut s = 0x243f6a8885a308d3;
    for i in 0..n {
        s = derive(s, i as u64);
        bytes.push(s as u8);
    }
    bytes
}

fn serialize(xs: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(xs.len() * 8);
    for &x in xs {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    bytes
}

fn write_fixed() -> (Vec<u64>, usize) {
    const N: usize = 4096;
    let mut xs = Vec::with_capacity(N);
    for i in 0..N {
        xs.push(derive(i as u64 + 1, 0));
    }
    let mut ops = 0;
    for p in 0..4096u64 {
        let salt = (p + 1).wrapping_mul(0x517cc1b727220a95);
        let mut prev = xs[N - 1] ^ salt;
        for (i, x) in xs.iter_mut().enumerate() {
            *x = (*x ^ (prev >> 7)).wrapping_add(salt + i as u64);
            prev = *x;
        }
        ops += N;
    }
    (xs, ops)
}

fn write_dynamic(n: usize, passes: usize, stride: usize) -> (Vec<u64>, usize) {
    let mut xs = Vec::with_capacity(n);
    for i in 0..n {
        xs.push(derive(i as u64, 0x13198a2e03707344));
    }
    let mut ops = 0;
    for p in 0..passes {
        let salt = (p as u64 + 3).wrapping_mul(0x2545f4914f6cdd1d);
        let mut prev = xs[n - 1] ^ salt;
        let mut i = p % stride;
        while i < n {
            xs[i] = (xs[i] ^ (prev >> 5)).wrapping_add(salt + i as u64);
            prev = xs[i];
            i += stride;
            ops += 1;
        }
        let tail = n - 1 - p % n;
        xs[tail] = (xs[tail] ^ prev).wrapping_add(p as u64);
        ops += 1;
    }
    (xs, ops)
}

fn push_fixed() -> (Vec<u64>, usize) {
    const N: usize = 2048;
    const PASSES: usize = 2048;
    let mut carry = 0x6a09e667f3bcc908;
    let mut last = Vec::new();
    let mut ops = 0;
    for p in 0..PASSES {
        let mut xs = Vec::new();
        let base = carry ^ (p as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15);
        for i in 0..N as u64 {
            xs.push((base ^ (i << 3)).wrapping_add(i.wrapping_mul(0xbf58476d1ce4e5b9)));
        }
        carry = derive(carry, xs[0] ^ xs[N / 2] ^ xs[N - 1]);
        ops += N;
        if p + 1 == PASSES {
            last = xs;
        }
    }
    last[0] ^= carry;
    (last, ops)
}

fn push_dynamic(max_len: usize, passes: usize) -> (Vec<u64>, usize) {
    let edges = [
        0, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256,
        257, 511, 512, 513,
    ];
    let mut carry = 0xbb67ae8584caa73bu64;
    let mut last = Vec::new();
    let mut ops = 0;
    for p in 0..passes {
        let edge = edges[p % edges.len()];
        let mut edge_xs = Vec::new();
        for i in 0..edge {
            edge_xs.push((carry ^ p as u64).wrapping_add((i * 17) as u64));
        }
        ops += edge;
        let tag = if edge > 0 {
            edge_xs[edge - 1] ^ edge_xs.len() as u64
        } else {
            0xa5a5
        };
        carry = derive(carry, tag);

        let mut xs = Vec::with_capacity(p % 13 + 1);
        let target = if p + 1 == passes {
            max_len
        } else {
            64 + (p * 131) % max_len.saturating_sub(64).max(1)
        };
        for i in 0..target {
            xs.push((carry ^ (i * 0x9e37) as u64).wrapping_add(p as u64));
        }
        ops += target;
        if target > 0 {
            carry = derive(carry, xs[0] ^ xs[target - 1] ^ target as u64);
        }
        if p + 1 == passes {
            last = xs;
        }
    }
    last[0] ^= carry;
    (last, ops)
}

fn drain(stack: &mut Vec<u64>, out: &mut [u64]) -> usize {
    let mut slot = 0;
    while let Some(v) = stack.pop() {
        out[slot] ^= v;
        slot += 1;
    }
    slot
}

fn push_pop_fixed() -> (Vec<u64>, usize) {
    const N: usize = 1024;
    let mut out = Vec::with_capacity(N);
    for i in 0..N {
        out.push(derive(i as u64 + 100, 0));
    }
    let mut ops = 0;
    let mut acc = 0x3c6ef372fe94f82bu64;
    for p in 0..2048u64 {
        let mut stack = Vec::new();
        for i in 0..N {
            stack.push((acc ^ p).wrapping_add((i * 31) as u64));
        }
        ops += N;
        for i in 0..N / 2 {
            if let Some(v) = stack.pop() {
                acc = (acc ^ v).wrapping_add(i as u64);
            }
        }
        ops += N / 2;
        for i in 0..N / 2 {
            stack.push((acc ^ (i * 13) as u64).wrapping_add(p));
        }
        ops += N / 2;
        let slot = drain(&mut stack, &mut out);
        ops += slot;
        if stack.pop().is_none() {
            acc = derive(acc, slot as u64);
        }
    }
    out[0] ^= acc;
    (out, ops)
}

fn push_pop_dynamic(peak: usize, passes: usize) -> (Vec<u64>, usize) {
    let mut out = Vec::with_capacity(peak);
    for i in 0..peak {
        out.push(derive(i as u64, 0x510e527fade682d1));
    }
    let mut ops = 0;
    let mut acc = 0x9b05688c2b3e6c1fu64;
    for p in 0..passes {
        let mut stack = Vec::new();
        let wave = p % peak + 1;
        for i in 0..wave {
            stack.push((acc ^ p as u64).wrapping_add((i * 29) as u64));
        }
        ops += wave;
        for k in 0..wave / 3 {
            if let Some(v) = stack.pop() {
                acc = (acc ^ v).wrapping_add(k as u64);
                ops += 1;
            }
        }
        let keep = stack.len() / 2;
        stack.truncate(keep);
        let regrow = peak - keep;
        for j in 0..regrow {
            stack.push((acc ^ (j * 19) as u64).wrapping_add((p + keep) as u64));
        }
        ops += regrow;
        let slot = drain(&mut stack, &mut out);
        ops += slot;
        if stack.pop().is_none() {
            stack.clear();
            acc = derive(acc, (slot ^ wave) as u64);
        }
    }
    out[0] ^= acc;
    (out, ops)
}

fn append_fixed() -> (Vec<u8>, usize) {
    let hdr = source(16);
    let body = source(48);
    let mut last = Vec::new();
    let mut carry = 0x1f83d9abfb41bd6bu64;
    let mut ops = 0;
    for p in 0..2048u64 {
        let mut buf = Vec::new();
        for c in 0..256u64 {
            buf.extend_from_slice(&hdr);
            buf.extend_from_slice(&body);
            buf.push((carry ^ p ^ c) as u8);
            ops += 65;
        }
        let n = buf.len();
        carry = derive(carry, u64::from(buf[0]) ^ u64::from(buf[n - 1]) ^ n as u64);
        if p + 1 == 2048 {
            last = buf;
        }
    }
    last[..4].copy_from_slice(&(carry as u32).to_le_bytes());
    (last, ops)
}

fn append_dynamic(chunks: usize, passes: usize) -> (Vec<u8>, usize) {
    let src = source(1024);
    let sizes = [0, 1, 3, 7, 8, 15, 16, 31, 32, 63, 64, 127, 256, 513];
    let mut last = Vec::new();
    let mut carry = 0x5be0cd19137e2179u64;
    let mut ops = 0;
    for p in 0..passes {
        let mut buf = Vec::new();
        for c in 0..chunks {
            let size = sizes[(p + c * 3) % sizes.len()];
            let off = (p * 7 + c * 11) % (1024 - size);
            buf.extend_from_slice(&src[off..off + size]);
            buf.push((carry + c as u64 + p as u64) as u8);
            ops += size + 1;
        }
        let n = buf.len();
        if n > 0 {
            carry = derive(carry, u64::from(buf[0]) ^ u64::from(buf[n - 1]) ^ n as u64);
        }
        if p + 1 == passes {
            last = buf;
        }
    }
    if last.len() >= 4 {
        last[..4].copy_from_slice(&(carry as u32).to_le_bytes());
    }
    (last, ops)
}

fn word_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn frame_log(records: usize, batches: usize) -> (Vec<u8>, usize) {
    let pool = source(512);
    let mut latest = vec![0; 128];
    let mut arena = Vec::new();
    let mut offsets = Vec::new();
    let mut undo = Vec::new();
    let mut compacted = Vec::new();
    let mut carry = 0x428a2f98d728ae22u64;
    let mut ops = 0;

    for b in 0..batches {
        arena.clear();
        offsets.clear();
        undo.clear();
        latest.fill(0);
        for r in 0..records {
            let h = derive(carry, (b * 1009 + r * 37) as u64);
            if h & 31 == 0 && !undo.is_empty() {
                for _ in 0..3 {
                    let Some(mark) = undo.pop() else { break };
                    arena.truncate(mark);
                    offsets.pop();
                    ops += 1;
                }
                continue;
            }

            let key = (h % 128) as usize;
            let tomb = h & 15 == 15;
            let plen = if tomb {
                0
            } else {
                ((h >> 8) % 96) as usize + 1
            };
            let start = arena.len();
            arena.extend_from_slice(&0u32.to_le_bytes());
            arena.extend_from_slice(&(key as u32).to_le_bytes());
            arena.push(u8::from(!tomb));
            arena.extend_from_slice(&0u32.to_le_bytes());
            if plen > 0 {
                let off = (h >> 16) as usize % (512 - plen);
                arena.extend_from_slice(&pool[off..off + plen]);
            }
            let len = (arena.len() - start) as u32;
            let mut sum = len ^ key as u32;
            if plen > 0 {
                sum = sum.wrapping_add(u32::from(arena[start + 13]));
                sum = sum.wrapping_add(u32::from(arena[arena.len() - 1]));
            }
            arena[start..start + 4].copy_from_slice(&len.to_le_bytes());
            arena[start + 9..start + 13].copy_from_slice(&sum.to_le_bytes());
            offsets.push(start);
            undo.push(start);
            latest[key] = start + 1;
            ops += 1;
        }

        compacted.clear();
        let mut live_offsets = Vec::new();
        for &off in &offsets {
            let key = word_at(&arena, off + 4) as usize;
            if arena[off + 8] == 1 && latest[key] == off + 1 {
                let len = word_at(&arena, off) as usize;
                live_offsets.push(compacted.len() as u64);
                compacted.extend_from_slice(&arena[off..off + len]);
                ops += 1;
            }
        }
        carry = derive(carry, (live_offsets.len() ^ compacted.len() ^ b) as u64);
        if b + 1 == batches {
            compacted.extend_from_slice(&serialize(&live_offsets));
        }
    }
    if compacted.len() >= 4 {
        let v = word_at(&compacted, 0) ^ carry as u32;
        compacted[..4].copy_from_slice(&v.to_le_bytes());
    }
    (compacted, ops)
}

fn measure<T>(
    run: impl FnOnce() -> (Vec<T>, usize),
    encode: impl FnOnce(Vec<T>) -> Vec<u8>,
) -> (Vec<u8>, usize, usize, u128) {
    let start = Instant::now();
    let (out, ops) = run();
    let ns = start.elapsed().as_nanos();
    let final_len = out.len();
    (encode(out), ops, final_len, ns)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut row = args.next().unwrap_or_default();
    let mut dump = None;
    if row == "dump" {
        row = args.next().unwrap_or_default();
        dump = Some(args.next().unwrap_or_else(|| std::process::exit(2)));
    }
    let mut number = || {
        args.next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or_else(|| std::process::exit(2))
    };
    let words = |xs: Vec<u64>| serialize(&xs);
    let (bytes, ops, final_len, ns) = match row.as_str() {
        "list-write-fixed" => measure(write_fixed, words),
        "list-write-dynamic" => {
            let (len, passes, stride) = (number(), number(), number());
            measure(|| write_dynamic(len, passes, stride), words)
        }
        "list-push-fixed" => measure(push_fixed, words),
        "list-push-dynamic" => {
            let (max_len, passes) = (number(), number());
            measure(|| push_dynamic(max_len, passes), words)
        }
        "list-push-pop-fixed" => measure(push_pop_fixed, words),
        "list-push-pop-dynamic" => {
            let (peak, passes) = (number(), number());
            measure(|| push_pop_dynamic(peak, passes), words)
        }
        "bytes-append-fixed" => measure(append_fixed, std::convert::identity),
        "bytes-append-dynamic" => {
            let (chunks, passes) = (number(), number());
            measure(|| append_dynamic(chunks, passes), std::convert::identity)
        }
        "consumer-frame-log" => {
            let (records, batches) = (number(), number());
            measure(|| frame_log(records, batches), std::convert::identity)
        }
        _ => std::process::exit(2),
    };
    let digest = sha256::hex(&bytes);
    if let Some(path) = dump {
        std::fs::write(path, &bytes).unwrap();
    }
    println!(r#"{{"ops":{ops},"final_len":{final_len},"sha256":"{digest}","kernel_ns":{ns}}}"#);
}
