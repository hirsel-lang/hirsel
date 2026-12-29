use data_encoding::BASE64URL_NOPAD;
use std::fs;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

fn word(out: &mut Vec<u8>, x: usize) {
    out.extend(u16::try_from(x).unwrap().to_be_bytes());
}

pub fn frame(out: &mut Vec<u8>, packet: &[u8]) {
    word(out, packet.len());
    out.extend(packet);
}

fn name(label: &str) -> Vec<u8> {
    let mut out = vec![label.len() as u8];
    out.extend(label.as_bytes());
    out.extend(b"\x07ExAmPle\x04test\0");
    out
}

fn pointer(pos: usize) -> [u8; 2] {
    assert!(pos < 16384);
    (0xc000 | pos as u16).to_be_bytes()
}

fn question(id: u16, answers: usize, ns: usize, ar: usize) -> Vec<u8> {
    let mut p = id.to_be_bytes().to_vec();
    word(
        &mut p,
        if answers == 0 {
            0x0100
        } else {
            0x8580 | (id as usize & 0x30)
        },
    );
    for n in [1, answers, ns, ar] {
        word(&mut p, n);
    }
    p.extend(name(&format!("Ns{id:04x}")));
    word(&mut p, [1, 28, 15, 16, 64, 33, 2, 65][id as usize % 8]);
    word(&mut p, 1);
    p
}

fn rr(p: &mut Vec<u8>, owner: &[u8], kind: usize, ttl: u32, body: &[u8]) {
    p.extend(owner);
    word(p, kind);
    word(p, if kind == 41 { 1232 } else { 1 });
    p.extend(ttl.to_be_bytes());
    frame(p, body);
}

fn chain(id: u16, n: usize) -> Vec<u8> {
    let mut p = question(id, n, 0, 0);
    let mut prev = 12;
    for _ in 0..n {
        let start = p.len();
        rr(&mut p, &pointer(prev), 1, 60, &[192, 0, 2, 1]);
        prev = start;
    }
    p
}

fn answer(g: &mut SplitMix64, id: u16, n: usize, large: bool) -> Vec<u8> {
    let mut p = question(id, n, usize::from(large) * 2, usize::from(large));
    let mut prev = 12;
    for i in 0..n {
        let x = g.next();
        let kind = if large {
            [1, 28, 1, 16, 5, 15, 33, 2, 64, 65, 257, 12][i % 12]
        } else {
            [1, 28, 1, 16, 5, 15, 33, 2][x as usize % 8]
        };
        let body = match kind {
            1 => x.to_be_bytes()[4..].to_vec(),
            28 => [&x.to_be_bytes()[..], &g.next().to_be_bytes()].concat(),
            2 | 5 | 12 => [&b"\x03Web"[..], &pointer(19)].concat(),
            15 => [&b"\0\x0a\x04Mail"[..], &pointer(19)].concat(),
            16 => [&b"\0\x08"[..], &x.to_be_bytes()].concat(),
            33 => [&b"\0\x01\0\x02\x01\xbb"[..], &name("Srv")].concat(),
            64 | 65 => [
                &b"\0\x01"[..],
                &name("Alt"),
                b"\0\x01\0\x06\x02h2\x02h3\0\x03\0\x02\x01\xbb",
            ]
            .concat(),
            257 => b"\x80\x05issueca.example".to_vec(),
            _ => unreachable!(),
        };
        let start = p.len();
        rr(&mut p, &pointer(prev), kind, (x as u32) % 86400, &body);
        if large {
            prev = start;
        }
    }
    if large {
        rr(&mut p, &pointer(19), 2, 7200, &pointer(12));
        let mut soa = pointer(12).to_vec();
        soa.extend(b"\x0aHostmaster");
        soa.extend(pointer(19));
        for v in [g.next() as u32, 3600, 600, 7200, 60] {
            soa.extend(v.to_be_bytes());
        }
        rr(&mut p, &pointer(19), 6, 7200, &soa);
        rr(
            &mut p,
            &[0],
            41,
            0x01008000,
            b"\xfd\xe9\0\x04\x00\x01\x80\xff",
        );
    }
    p
}

fn distinct(id: u16) -> Vec<u8> {
    let mut p = question(id, 96, 0, 0);
    for i in 0..96 {
        let zone = if i < 80 { i } else { i - 16 };
        let mut owner = vec![5];
        owner.extend(format!("X{zone:04x}").as_bytes());
        owner.extend(format!("\x05Y{zone:04x}").as_bytes());
        owner.extend(pointer(19));
        rr(&mut p, &owner, 1, 3600, &[192, 0, 2, i]);
    }
    p
}

fn broken(id: u16, k: usize) -> Vec<u8> {
    let mut p = question(id, 1, 0, 0);
    let here = p.len();
    match k {
        0 | 1 => rr(&mut p, &pointer(here + k * 2), 1, 60, &[0; 4]),
        2 => {
            let mut long = vec![];
            for _ in 0..4 {
                long.push(63);
                long.extend([b'X'; 63]);
            }
            long.push(0);
            rr(&mut p, &long, 1, 60, &[0; 4]);
        }
        3 => rr(&mut p, &[64; 65], 1, 60, &[0; 4]),
        4 => {
            rr(&mut p, &pointer(12), 28, 60, &[0; 16]);
            p.pop();
        }
        5 => rr(&mut p, &pointer(12), 16, 60, b"\x05ab"),
        6 => rr(&mut p, &pointer(12), 1, 60, b"ab"),
        7 => rr(&mut p, &pointer(12), 257, 60, b"\0\x02-xz"),
        8 => rr(
            &mut p,
            &pointer(12),
            64,
            60,
            b"\0\x01\0\0\x03\0\x02\0\x35\0\x03\0\x02\0\x35",
        ),
        9 => rr(&mut p, &pointer(12), 5, 60, &pointer(here + 12)),
        10 => {
            p = question(id, 0, 0, 0);
            p.push(99);
        }
        11 => rr(&mut p, &pointer(4), 1, 60, &[0; 4]),
        12 => return chain(id, 128),
        13 => rr(&mut p, &pointer(12), 16, 60, b""),
        14 => rr(&mut p, &pointer(12), 64, 60, b"\0\x01\xc0\x0c"),
        15 => {
            p = question(id, 0, 0, 1);
            rr(&mut p, &[0], 41, 0, b"\xfd\xe9\0\x04a");
        }
        _ => unreachable!(),
    }
    p
}

pub fn generate() {
    let mut rng = SplitMix64(0x444e5357);
    let mut get = vec![];
    for (shape, count) in [
        ("query", 6144),
        ("answer", 6144),
        ("large", 3072),
        ("distinct", 1024),
        ("bad", 512),
    ] {
        let mut buf = vec![];
        for i in 0..count {
            let id = rng.next() as u16;
            let p = match shape {
                "query" => {
                    let q = question(id, 0, 0, 0);
                    frame(
                        &mut get,
                        format!("?dns={}", BASE64URL_NOPAD.encode(&q)).as_bytes(),
                    );
                    q
                }
                "answer" => answer(&mut rng, id, 1 + (id as usize % 4), false),
                "large" if i % 16 == 0 => chain(id, 127),
                "large" => answer(&mut rng, id, 48 + (id as usize % 8), true),
                "distinct" => distinct(id),
                "bad" => broken(id, i % 16),
                _ => unreachable!(),
            };
            frame(&mut buf, &p);
        }
        fs::write(format!("{shape}.bin"), buf).unwrap();
    }
    fs::write("get.bin", get).unwrap();
}
