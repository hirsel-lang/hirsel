use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use clap::error::ErrorKind;
use cli_dispatch_startup_peer::{build_command, format_dispatch};

struct Vector {
    kind: String,
    argv: Vec<String>,
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut buf = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    buf.extend_from_slice(data);
    buf.push(0x80);
    while (buf.len() % 64) != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = dst.wrapping_add(add);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(hex, "{:08x}", word);
    }
    hex
}

fn load_schedule(path: &str) -> (Vec<Vector>, String) {
    let raw = fs::read(path).expect("cannot read schedule");
    let sha = sha256_hex(&raw);
    let text = String::from_utf8(raw).expect("schedule not utf-8");
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert!(cols.len() >= 3, "malformed schedule row");
        let argc: usize = cols[2].parse().expect("bad argc");
        assert_eq!(cols.len(), 3 + argc, "argc mismatch");
        let mut argv = Vec::with_capacity(argc + 1);
        argv.push("htool".to_string());
        for c in &cols[3..] {
            argv.push((*c).to_string());
        }
        out.push(Vector {
            kind: cols[0].to_string(),
            argv,
        });
    }
    (out, sha)
}

fn perf_toggle(fifo: &Option<(String, String)>, cmd: &str) {
    if let Some((ctl, ack)) = fifo {
        let mut f = OpenOptions::new()
            .write(true)
            .open(ctl)
            .expect("open perf.ctl");
        f.write_all(cmd.as_bytes()).expect("write perf.ctl");
        drop(f);
        let mut a = OpenOptions::new()
            .read(true)
            .open(ack)
            .expect("open perf.ack");
        let mut buf = [0u8; 5];
        a.read_exact(&mut buf).expect("read perf.ack");
        assert_eq!(&buf, b"ack\n\0", "unexpected perf ack");
    }
}

fn eval_vector(argv: &[String]) -> (u64, u8, String) {
    let cmd = build_command();
    match cmd.try_get_matches_from(argv.iter().map(|s| s.as_str())) {
        Ok(m) => (0, 1, format_dispatch(&m)),
        Err(e) => match e.kind() {
            ErrorKind::DisplayVersion => (0, 2, e.render().to_string()),
            ErrorKind::DisplayHelp => (0, 3, e.render().to_string()),
            _ => (2, 4, e.render().to_string()),
        },
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(
        args.len() >= 2,
        "usage: parse_clap <schedule.tsv> [rounds] [--perf-fifo <ctl> <ack>]"
    );
    let sched_path = &args[1];
    let rounds: u64 = args.get(2).map(|s| s.parse().expect("bad rounds")).unwrap_or(50);
    let fifo = if args.len() >= 6 && args[3] == "--perf-fifo" {
        if Path::new(&args[4]).exists() && Path::new(&args[5]).exists() {
            Some((args[4].clone(), args[5].clone()))
        } else {
            None
        }
    } else {
        None
    };

    let (vectors, sched_sha) = load_schedule(sched_path);
    let n = vectors.len() as u64;

    let mut oracle_buf = Vec::new();
    for (i, v) in vectors.iter().enumerate() {
        let (code, tag, text) = eval_vector(&v.argv);
        let expect_code = if v.kind == "error" { 2 } else { 0 };
        assert_eq!(code, expect_code, "vector {i}: exit code mismatch");
        if tag == 3 {
            assert!(text.contains("Usage: htool"), "vector {i}: missing Usage");
            oracle_buf.extend_from_slice(b"0\thelp\t1\n");
        } else if tag == 4 {
            assert!(text.contains("error:"), "vector {i}: missing error:");
            oracle_buf.extend_from_slice(b"2\terror\t1\n");
        } else {
            oracle_buf.extend_from_slice(format!("{code}\t").as_bytes());
            oracle_buf.extend_from_slice(text.as_bytes());
        }
    }
    let digest = sha256_hex(&oracle_buf);

    let mut exact_bytes: u64 = 0;
    let mut nonempty_other: u64 = 0;
    let mut exit_sum: u64 = 0;
    perf_toggle(&fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for v in &vectors {
            let (code, tag, text) = eval_vector(&v.argv);
            exit_sum += code;
            if tag == 1 || tag == 2 {
                exact_bytes += text.len() as u64;
            } else if !text.is_empty() {
                nonempty_other += 1;
            }
        }
    }
    let kernel_ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(&fifo, "disable\n");

    let units = n * rounds;
    println!(
        "{{\"vectors\":{n},\"rounds\":{rounds},\"units\":{units},\"kernel_ns\":{kernel_ns},\"output_bytes\":{exact_bytes},\"nonempty_other\":{nonempty_other},\"exit_sum\":{exit_sum},\"schedule_sha256\":\"{sched_sha}\",\"digest\":\"{digest}\"}}"
    );
}
