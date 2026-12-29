use std::{
    env, fs,
    io::{Read, Write},
    time::Instant,
};
use webrtc_sdp::{parse_sdp, SdpSession};

const OFF: u64 = 1469598103934665603;
const PRIME: u64 = 1099511628211;

fn fold(mut h: u64, b: &[u8]) -> u64 {
    h = h.wrapping_mul(PRIME).wrapping_add(b.len() as u64);
    for x in b {
        h = h.wrapping_mul(PRIME).wrapping_add(*x as u64);
    }
    h
}
fn word(h: u64, x: u64) -> u64 {
    h.wrapping_mul(PRIME).wrapping_add(x)
}
fn input(path: &str) -> Vec<u8> {
    fs::read(path).unwrap()
}
fn parse(raw: &[u8]) -> SdpSession {
    parse_sdp(std::str::from_utf8(raw).unwrap(), false).unwrap()
}
fn toggle(ctl: &str, ack: &str, cmd: &[u8]) {
    let mut c = fs::OpenOptions::new().write(true).open(ctl).unwrap();
    c.write_all(cmd).unwrap();
    drop(c);
    let mut a = fs::File::open(ack).unwrap();
    let mut b = Vec::new();
    let mut chunk = [0u8; 64];
    loop {
        let n = a.read(&mut chunk).unwrap();
        assert!(n > 0);
        b.extend_from_slice(&chunk[..n]);
        if b.ends_with(b"ack\n\0") {
            break;
        }
        assert!(b.len() < 64);
    }
}
fn selected(line: &str) -> bool {
    let p = line.trim_end_matches('\r');
    if p.starts_with("v=")
        || p.starts_with("o=")
        || p.starts_with("s=")
        || p.starts_with("t=")
        || p.starts_with("c=")
        || p.starts_with("m=")
    {
        return true;
    }
    p.starts_with("a=group:BUNDLE")
        || p.starts_with("a=mid:")
        || p.starts_with("a=sendrecv")
        || p.starts_with("a=sendonly")
        || p.starts_with("a=recvonly")
        || p.starts_with("a=inactive")
        || p.starts_with("a=rtpmap:")
        || p.starts_with("a=fmtp:")
        || p.starts_with("a=rtcp-fb:")
        || p.starts_with("a=extmap:")
        || p.starts_with("a=rid:")
        || p.starts_with("a=simulcast:")
        || p.starts_with("a=rtcp-mux")
        || p.starts_with("a=rtcp-rsize")
        || p.starts_with("a=ice-ufrag:")
        || p.starts_with("a=ice-pwd:")
        || p.starts_with("a=fingerprint:")
        || p.starts_with("a=setup:")
        || p.starts_with("a=tls-id:")
        || p.starts_with("a=candidate:")
        || p.starts_with("a=end-of-candidates")
        || p.starts_with("a=sctp-port:")
        || p.starts_with("a=max-message-size:")
}
fn transport_attr(line: &str) -> bool {
    line.starts_with("a=ice-ufrag:")
        || line.starts_with("a=ice-pwd:")
        || line.starts_with("a=fingerprint:")
        || line.starts_with("a=setup:")
        || line.starts_with("a=tls-id:")
        || line.starts_with("a=candidate:")
        || line.starts_with("a=end-of-candidates")
}
fn origin_projection(line: &str) -> String {
    let fields: Vec<&str> = line[2..].split_whitespace().collect();
    if fields.len() >= 5 {
        format!(
            "o={} {} {} {} {} *",
            fields[0], fields[1], fields[2], fields[3], fields[4]
        )
    } else {
        line.to_string()
    }
}
fn shared_payload(pt: &str) -> bool {
    matches!(
        pt,
        "63" | "96" | "97" | "98" | "99" | "102" | "103" | "111" | "120" | "121" | "45" | "46"
    )
}
fn canonical_line(line: &str) -> Option<String> {
    if line.starts_with("m=") {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 4 {
            let mut out = format!("{} {} {}", fields[0], fields[1], fields[2]);
            for pt in &fields[3..] {
                if *pt == "webrtc-datachannel" || shared_payload(pt) {
                    out.push(' ');
                    out.push_str(pt);
                }
            }
            return Some(out);
        }
    }
    if line.starts_with("a=rtpmap:")
        || line.starts_with("a=fmtp:")
        || line.starts_with("a=rtcp-fb:")
    {
        let rest = &line[2..];
        let Some((head, tail)) = rest.split_once(' ') else {
            return Some(line.to_string());
        };
        let Some((_, pt)) = head.split_once(':') else {
            return Some(line.to_string());
        };
        if !shared_payload(pt) || (line.starts_with("a=rtcp-fb:") && tail.starts_with("goog-remb"))
        {
            return None;
        }
        if line.starts_with("a=fmtp:") {
            let mut params: Vec<&str> = tail.split(';').collect();
            params.sort_unstable();
            return Some(format!(
                "a={}:{} {}",
                &head[..head.len() - pt.len() - 1],
                pt,
                params.join(";")
            ));
        }
    }
    if line.starts_with("a=extmap:") {
        let id = line[9..]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        if matches!(id, "6" | "7" | "14") {
            return None;
        }
    }
    if line.starts_with("a=candidate:") {
        return Some(line.replace(" UDP ", " udp "));
    }
    Some(line.to_string())
}
fn projection(text: &str) -> u64 {
    // The two models place bundled ICE/DTLS attributes at different levels and
    // choose different origin addresses.  Build a small semantic form outside
    // the timed window, retaining the shared fields and section identity.
    let mut session: Vec<String> = Vec::new();
    let mut session_transport: Vec<String> = Vec::new();
    let mut sections: Vec<Vec<String>> = Vec::new();
    let mut scoped: Vec<Vec<String>> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if !selected(line) {
            continue;
        }
        let Some(line) = canonical_line(line) else {
            continue;
        };
        if line.starts_with("m=") {
            sections.push(vec![line.to_string()]);
            scoped.push(Vec::new());
        } else if line.starts_with("a=") {
            if transport_attr(&line) {
                if let Some(attrs) = scoped.last_mut() {
                    attrs.push(line.to_string());
                } else {
                    session_transport.push(line.to_string());
                }
            } else if let Some(sec) = sections.last_mut() {
                sec.push(line.to_string());
            } else {
                session.push(line.to_string());
            }
        } else if line.starts_with("o=") {
            session.push(origin_projection(&line));
        } else if line.starts_with("v=") || line.starts_with("s=") || line.starts_with("t=") {
            session.push(line.to_string());
        } else if line.starts_with("c=") {
            if let Some(sec) = sections.last_mut() {
                sec.push(line.to_string());
            } else {
                session.push(line.to_string());
            }
        }
    }
    let mut out: Vec<String> = session;
    out.sort();
    out.dedup();
    let mut shared_transport = session_transport;
    for attrs in &scoped {
        for attr in attrs {
            if !shared_transport.contains(attr) {
                shared_transport.push(attr.clone());
            }
        }
    }
    for (i, mut sec) in sections.into_iter().enumerate() {
        let mut attrs = scoped[i].clone();
        attrs.extend(shared_transport.iter().cloned());
        attrs.sort();
        attrs.dedup();
        sec.extend(attrs);
        sec.sort();
        sec.dedup();
        for line in sec {
            out.push(format!("{}:{}", i, line));
        }
    }
    out.sort();
    let mut h = OFF;
    for x in out {
        h = fold(h, x.as_bytes());
        h = fold(h, b"\n");
    }
    h
}
fn normalize(path: &str) {
    println!("{}", projection(&String::from_utf8(input(path)).unwrap()));
}
fn repeats(row: &str) -> u64 {
    match row {
        "compact" | "compact.sdp" | "write-compact" | "write-compact.sdp" => 20000,
        "simulcast8" | "simulcast8.sdp" | "write-simulcast8" | "write-simulcast8.sdp" => 2000,
        "simulcast16" | "simulcast16.sdp" | "write-simulcast16" | "write-simulcast16.sdp" => 1000,
        "answer" | "answer.sdp" | "write-answer" | "write-answer.sdp" => 10000,
        _ => 10000,
    }
}
fn scalar(s: &SdpSession) -> u64 {
    s.version
        .wrapping_add((s.media.len() as u64) << 16)
        .wrapping_add((s.attribute.len() as u64) << 32)
        .wrapping_add((s.warnings.len() as u64) << 48)
}
fn sample_fold(h: u64, b: &[u8]) -> u64 {
    let n = b.len() as u64;
    let first = b.first().copied().unwrap_or(0) as u64;
    let last = b.last().copied().unwrap_or(0) as u64;
    h.wrapping_mul(PRIME)
        .wrapping_add(n ^ (first << 8) ^ (last << 16))
}
fn harness(row: &str, path: &str) {
    let n = repeats(row);
    let writing = row.starts_with("write-");
    let seed = fold(OFF, &input(path));
    let start = Instant::now();
    let mut work = seed;
    if writing {
        let bytes = [17u8, 31, 47, 63, 79, 95, 111, 127];
        for _ in 0..n {
            work = sample_fold(work, &bytes);
        }
    } else {
        let scalar = 0x9e3779b97f4a7c15u64;
        for _ in 0..n {
            work = fold(work, &scalar.to_le_bytes());
        }
    }
    let ns = start.elapsed().as_nanos();
    println!("{{\"work\":{},\"ops\":{},\"kernel_ns\":{}}}", work, n, ns);
}
fn run(row: &str, path: &str, ctl: Option<(&str, &str)>) {
    let raw = input(path);
    let text = std::str::from_utf8(&raw).unwrap();
    let n = repeats(row);
    let write = row.starts_with("write-");
    let prepared = parse(&raw);
    let wire_text = prepared.to_string();
    let projection = projection(&wire_text);
    let wire_digest = fold(OFF, wire_text.as_bytes());
    let input_digest = fold(OFF, &raw);
    if let Some((c, a)) = ctl {
        toggle(c, a, b"enable\n");
    }
    let start = Instant::now();
    let mut work = OFF;
    for _ in 0..n {
        if write {
            let s = prepared.to_string();
            work = sample_fold(work, s.as_bytes());
        } else {
            let s = parse(text.as_bytes());
            work = fold(work, &scalar(&s).to_le_bytes());
        }
    }
    let ns = start.elapsed().as_nanos();
    if let Some((c, a)) = ctl {
        toggle(c, a, b"disable\n");
    }
    println!("{{\"projection\":{},\"wire_digest\":{},\"input_digest\":{},\"work\":{},\"ops\":{},\"input_bytes\":{},\"kernel_ns\":{}}}",projection,wire_digest,input_digest,work,n,(raw.len() as u64)*n,ns);
}
fn refuse(_row: &str, path: &str, ctl: Option<(&str, &str)>) {
    let raw = input(path);
    let n = 10000u64;
    let text = std::str::from_utf8(&raw).unwrap();
    let input_digest = fold(OFF, &raw);
    if let Some((c, a)) = ctl {
        toggle(c, a, b"enable\n");
    }
    let start = Instant::now();
    let mut rejected = 0u64;
    let mut work = OFF;
    for _ in 0..n {
        match parse_sdp(text, false) {
            Ok(s) => work = fold(work, &scalar(&s).to_le_bytes()),
            Err(_) => {
                rejected += 1;
                work = word(work, 0);
            }
        }
    }
    let ns = start.elapsed().as_nanos();
    if let Some((c, a)) = ctl {
        toggle(c, a, b"disable\n");
    }
    println!("{{\"rejected\":{},\"work\":{},\"input_digest\":{},\"ops\":{},\"input_bytes\":{},\"kernel_ns\":{}}}",rejected,work,input_digest,n,(raw.len() as u64)*n,ns);
}
fn perf_fifo(args: &[String], start: usize) -> Option<(&str, &str)> {
    let mut i = start;
    while i + 2 < args.len() {
        if args[i] == "--perf-fifo" {
            return Some((args[i + 1].as_str(), args[i + 2].as_str()));
        }
        i += 1;
    }
    None
}
fn read_u32_le(raw: &[u8], at: usize) -> usize {
    (raw[at] as usize)
        | ((raw[at + 1] as usize) << 8)
        | ((raw[at + 2] as usize) << 16)
        | ((raw[at + 3] as usize) << 24)
}
fn audit(path: &str) {
    let raw = input(path);
    let count = read_u32_le(&raw, 0);
    let mut at = 4usize;
    let mut rejected = [0usize; 8];
    for _ in 0..count {
        let class = raw[at] as usize;
        let size = read_u32_le(&raw, at + 1);
        at += 5;
        let text = std::str::from_utf8(&raw[at..at + size]).unwrap();
        if parse_sdp(text, false).is_err() {
            rejected[class] += 1;
        }
        at += size;
    }
    assert_eq!(at, raw.len());
    println!(
        "cases={} rejected={} classes={:?}",
        count,
        rejected.iter().sum::<usize>(),
        rejected
    );
}
fn main() {
    let a: Vec<String> = env::args().collect();
    match a[1].as_str() {
        "normalize" => normalize(&a[2]),
        "oracle" => {
            let s = parse(&input(&a[2])).to_string();
            fs::write(&a[3], s).unwrap();
        }
        "harness" => harness(&a[2], &a[3]),
        "run" => run(&a[2], &a[3], perf_fifo(&a, 4)),
        "refuse" => refuse(&a[2], &a[3], perf_fifo(&a, 4)),
        "audit" => audit(&a[2]),
        _ => panic!(),
    }
}
