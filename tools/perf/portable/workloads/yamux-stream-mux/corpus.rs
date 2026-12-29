use std::{
    env,
    fs::File,
    io::{self, Write},
    path::Path,
};

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn header(kind: u8, flags: u16, id: u32, value: u32) -> [u8; 12] {
    let mut h = [0u8; 12];
    h[0] = 0;
    h[1] = kind;
    h[2..4].copy_from_slice(&flags.to_be_bytes());
    h[4..8].copy_from_slice(&id.to_be_bytes());
    h[8..12].copy_from_slice(&value.to_be_bytes());
    h
}

fn write_body(
    out: &mut File,
    stream: usize,
    offset: usize,
    len: usize,
    round: usize,
) -> io::Result<()> {
    let mut buf = [0u8; 16384];
    let slice = &mut buf[..len];
    for (j, slot) in slice.iter_mut().enumerate() {
        *slot = ((stream
            .wrapping_mul(29)
            .wrapping_add(offset.wrapping_mul(7))
            .wrapping_add(j.wrapping_mul(13))
            .wrapping_add(round.wrapping_mul(3)))
            & 255) as u8;
    }
    out.write_all(slice)
}

fn pick_body_len(rng: &mut u64, min_body: usize, max_body: usize) -> usize {
    if min_body == max_body {
        return min_body;
    }
    let r = splitmix(rng) as usize;
    match r & 3 {
        0 => min_body + ((r >> 2) % 449),
        1 => 512 + ((r >> 2) % 3585),
        2 => 4096 + ((r >> 2) % (max_body - 4096 + 1)),
        _ => max_body,
    }
}

/// Writes raw concatenated Yamux v0 wire frames:
/// - Opens streams in waves of at most `wave_size` (<= 256, matching rust-yamux and p2p).
/// - When `concurrent` is true and `streams > wave_size`, each wave of opens is followed by a
///   data round (> 64 KiB) before the next wave opens, so even 64 KiB receive chunks never carry
///   more than `wave_size` unaccepted opens while all `streams` stay open simultaneously for the
///   main interleaved rounds (with 64 B..16 KiB bodies).
/// - When `concurrent` is false (short-stream churn), each wave opens, sends its body + FIN,
///   and finishes before the next wave opens so rows are recycled.
fn write_trace(
    path: &Path,
    streams: usize,
    total_per_stream: usize,
    min_body: usize,
    max_body: usize,
    wave_size: usize,
    concurrent: bool,
) -> io::Result<()> {
    let mut out = File::create(path)?;
    let mut rng =
        0x59414d58_0000_0000u64 ^ (streams as u64) ^ ((total_per_stream as u64) << 16);
    let mut remaining = vec![total_per_stream; streams];
    let mut offsets = vec![0usize; streams];

    if concurrent {
        let mut round = 0usize;
        let mut start = 0usize;
        while start < streams {
            let end = (start + wave_size).min(streams);
            for stream in start..end {
                let syn = header(1, 1, (stream as u32) * 2 + 1, 0);
                out.write_all(&syn)?;
            }
            if end < streams {
                // Separate open waves with > 64 KiB of data while leaving >= max_body so every
                // stream participates in the full-concurrency interleaved phase with up to 16 KiB bodies.
                for stream in start..end {
                    let cap = remaining[stream].saturating_sub(max_body);
                    let r = splitmix(&mut rng) as usize;
                    let n = (512 + (r % 1537)).min(cap);
                    if n > 0 {
                        let h = header(0, 0, (stream as u32) * 2 + 1, n as u32);
                        out.write_all(&h)?;
                        write_body(&mut out, stream, offsets[stream], n, round)?;
                        remaining[stream] -= n;
                        offsets[stream] += n;
                    }
                }
                round += 1;
            }
            start = end;
        }
        // All `streams` are now open concurrently; interleave 64 B..16 KiB bodies until FIN.
        loop {
            let mut live = 0usize;
            for stream in 0..streams {
                if remaining[stream] == 0 {
                    continue;
                }
                live += 1;
                let pick = pick_body_len(&mut rng, min_body, max_body);
                let n = remaining[stream].min(pick);
                let fin = n == remaining[stream];
                let h = header(
                    0,
                    if fin { 4 } else { 0 },
                    (stream as u32) * 2 + 1,
                    n as u32,
                );
                out.write_all(&h)?;
                write_body(&mut out, stream, offsets[stream], n, round)?;
                remaining[stream] -= n;
                offsets[stream] += n;
            }
            if live == 0 {
                break;
            }
            round += 1;
        }
    } else {
        // Wave-by-wave churn: open wave_size streams, send their bodies + FIN, recycle before next wave.
        let mut start = 0usize;
        while start < streams {
            let end = (start + wave_size).min(streams);
            for stream in start..end {
                let syn = header(1, 1, (stream as u32) * 2 + 1, 0);
                out.write_all(&syn)?;
            }
            for stream in start..end {
                let n = remaining[stream];
                let h = header(0, 4, (stream as u32) * 2 + 1, n as u32);
                out.write_all(&h)?;
                write_body(&mut out, stream, 0, n, 0)?;
                remaining[stream] = 0;
                offsets[stream] = n;
            }
            start = end;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args_os();
    let _ = args.next();
    if args.next().as_deref() != Some(std::ffi::OsStr::new("generate")) {
        eprintln!("usage: corpus generate DIR");
        std::process::exit(2);
    }
    let dir = args.next().expect("DIR");
    let dir = Path::new(&dir);

    let mut headers = File::create(dir.join("headers.bin"))?;
    let mut state = 0x59414d58u64;
    for i in 0..131072u32 {
        let r = splitmix(&mut state);
        let kind = (i & 3) as u8;
        let (flags, id, value) = if kind == 2 {
            ((r as u16) & 3, 0, (r >> 32) as u32)
        } else if kind == 3 {
            (0, 0, 0)
        } else {
            (
                (r as u16) & 15,
                i.wrapping_mul(2).wrapping_add(1),
                (r >> 32) as u32,
            )
        };
        let h = header(kind, flags, id, value);
        headers.write_all(&h)?;
    }

    // 16 concurrent streams, 32 KiB each, bodies 64 B..16 KiB (~512 KiB total).
    write_trace(
        &dir.join("frames-16.bin"),
        16,
        32768,
        64,
        16384,
        16,
        true,
    )?;
    // 1,024 concurrent streams (4 waves of 256 separated by >64 KiB data), 18 KiB each,
    // bodies 64 B..16 KiB (~18.4 MiB total).
    // Shared by receive-1024 (17..4096 B chunks), receive-64k (64 KiB chunks),
    // receive-mtu (1,460 B chunks), send-1024 (64 KiB transport), send-mtu (1,460 B transport).
    write_trace(
        &dir.join("frames-1024.bin"),
        1024,
        18432,
        64,
        16384,
        256,
        true,
    )?;
    // 1 stream with large 16 KiB bodies (15 * 16 KiB = 240 KiB, within initial 256 KiB window).
    write_trace(
        &dir.join("frames-large.bin"),
        1,
        15 * 16384,
        16384,
        16384,
        1,
        true,
    )?;
    // 1,024 short streams in 16 waves of 64 (open, 64 B, FIN, recycled).
    write_trace(&dir.join("frames-short.bin"), 1024, 64, 64, 64, 64, false)?;
    Ok(())
}
