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

fn record(out: &mut File, frame: &[u8]) -> io::Result<()> {
    out.write_all(&(frame.len() as u32).to_le_bytes())?;
    out.write_all(frame)
}

fn frames(
    path: &Path,
    streams: usize,
    total: usize,
    chunk_cap: usize,
    short: bool,
) -> io::Result<()> {
    let mut out = File::create(path)?;
    let mut remaining = vec![if short { 64 } else { total }; streams];
    let mut offsets = vec![0usize; streams];
    for id in 0..streams {
        let syn = header(0, 1, (id as u32) * 2 + 1, 0);
        record(&mut out, &syn)?;
    }
    let mut round = 0usize;
    loop {
        let mut live = 0usize;
        for stream in 0..streams {
            if remaining[stream] == 0 {
                continue;
            }
            live += 1;
            let wobble = ((stream * 131 + round * 17) % chunk_cap.max(1)).max(17);
            let n = remaining[stream].min(wobble);
            let fin = n == remaining[stream];
            let mut frame = Vec::with_capacity(12 + n);
            frame.extend_from_slice(&header(
                0,
                if fin { 4 } else { 0 },
                (stream as u32) * 2 + 1,
                n as u32,
            ));
            for j in 0..n {
                let x = ((stream * 29 + offsets[stream] * 7 + j * 13 + round * 3) & 255) as u8;
                frame.push(x);
            }
            record(&mut out, &frame)?;
            remaining[stream] -= n;
            offsets[stream] += n;
        }
        if live == 0 {
            break;
        }
        round += 1;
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
    frames(&dir.join("frames-16.bin"), 16, 64 + 16384, 4096, false)?;
    frames(&dir.join("frames-1024.bin"), 1024, 64 + 16384, 4096, false)?;
    frames(&dir.join("frames-64k.bin"), 1024, 64 + 16384, 4096, false)?;
    frames(&dir.join("frames-large.bin"), 1, 128 * 1024, 4096, false)?;
    frames(&dir.join("frames-short.bin"), 1024, 64, 64, true)?;
    Ok(())
}
