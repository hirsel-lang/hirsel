mod corpus;
mod reference;

use corpus::frame;
use hickory_proto::{
    op::Message,
    serialize::binary::{BinEncodable, BinEncoder, NameEncoding},
};
use std::{
    fs::{self, File},
    hint::black_box,
    io::{Read, Write},
    path::Path,
    time::Instant,
};

fn records(mut raw: &[u8]) -> Vec<&[u8]> {
    let mut out = vec![];
    while !raw.is_empty() {
        let n = u16::from_be_bytes(raw[..2].try_into().unwrap()) as usize;
        assert!(n > 0);
        out.push(&raw[2..2 + n]);
        raw = &raw[2 + n..];
    }
    out
}

fn emit(m: &Message, out: &mut Vec<u8>, compress: bool) {
    out.clear();
    let mut enc = BinEncoder::new(out);
    if !compress {
        enc.set_name_encoding(NameEncoding::Uncompressed);
    }
    m.emit(&mut enc).unwrap();
}

fn projection(packet: &[u8]) -> Vec<u8> {
    let mut plain = vec![];
    emit(&Message::from_vec(packet).unwrap(), &mut plain, false);
    plain
}

fn oracle(cross: bool) {
    for shape in ["query", "answer", "large", "distinct"] {
        let raw = fs::read(format!("{shape}.bin")).unwrap();
        let other = if cross {
            fs::read(format!("hirsel-{shape}.bin")).unwrap()
        } else {
            vec![]
        };
        let incoming = records(&other);
        let packets = records(&raw);
        let mut plain = vec![];
        let mut wire = vec![];
        let mut tmp = Vec::with_capacity(65535);
        if cross {
            assert_eq!(packets.len(), incoming.len());
        }
        for (i, p) in packets.iter().enumerate() {
            let expected = reference::expand(p).unwrap();
            if cross {
                assert_eq!(
                    projection(incoming[i]),
                    expected,
                    "Hirsel -> Hickory {shape} {i}"
                );
                assert_eq!(reference::expand(incoming[i]).unwrap(), expected);
            } else {
                assert_eq!(projection(p), expected, "Hickory {shape} {i}");
                frame(&mut plain, &expected);
                emit(&Message::from_vec(p).unwrap(), &mut tmp, true);
                assert_eq!(reference::expand(&tmp).unwrap(), expected);
                frame(&mut wire, &tmp);
            }
        }
        if !cross {
            fs::write(format!("peer-{shape}.bin"), &wire).unwrap();
            fs::write(format!("plain-{shape}.bin"), plain).unwrap();
        }
        println!(
            "{shape} packets={} input={} encoded={}",
            packets.len(),
            raw.len() - 2 * packets.len(),
            wire.len() + other.len() - 2 * packets.len()
        );
    }
    if cross {
        return;
    }
    let bad = fs::read("bad.bin").unwrap();
    let mut shared = vec![];
    let mut counts = [0usize; 16];
    for (i, p) in records(&bad).into_iter().enumerate() {
        let reason = reference::expand(p).unwrap_err();
        let refused = Message::from_vec(p).is_err();
        if i < 16 {
            println!("bad {i} {reason} peer_refused={refused}");
        }
        if i % 16 < 10 {
            assert!(refused);
        }
        if refused {
            frame(&mut shared, p);
            counts[i % 16] += 1;
        }
    }
    assert!(counts.iter().all(|n| matches!(n, 0 | 32)));
    println!("shared refusals {counts:?}");
    fs::write("refuse.bin", shared).unwrap();
}
fn toggle(a: &[String], cmd: &[u8]) {
    if a.len() == 7 && Path::new(&a[5]).exists() {
        File::options()
            .write(true)
            .open(&a[5])
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&a[6]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    match a[1].as_str() {
        "generate" => return corpus::generate(),
        "check" => return oracle(false),
        "cross" => return oracle(true),
        _ => (),
    }
    let (mode, shape) = a[2].split_once('-').unwrap();
    let passes: usize = a[3].parse().unwrap();
    let raw = fs::read(Path::new(&a[1]).join(format!("{shape}.bin"))).unwrap();
    let packets = records(&raw);
    let units = packets.len() * passes;
    let bytes = (raw.len() - 2 * packets.len()) * passes;
    let mut owned = vec![];
    let mut buf = Vec::with_capacity(65535);
    let mut digest = 0u64;
    let mut size = 0usize;
    if mode == "encode" || mode == "drop" {
        for _ in 0..if mode == "drop" { passes } else { 1 } {
            for p in &packets {
                let m = Message::from_vec(p).unwrap();
                if mode == "drop" {
                    digest += m.metadata.id as u64;
                }
                owned.push(m);
            }
        }
    }
    toggle(&a, b"enable\n");
    let start = Instant::now();
    match mode {
        "decode" => {
            for _ in 0..passes {
                for p in &packets {
                    let m = Message::from_vec(black_box(p)).unwrap();
                    digest += black_box(&m).metadata.id as u64;
                }
            }
        }
        "drop" => black_box(&mut owned).clear(),
        "encode" => {
            for _ in 0..passes {
                for m in &owned {
                    emit(black_box(m), &mut buf, true);
                    size += black_box(&buf).len();
                    digest += u16::from_be_bytes([buf[0], buf[1]]) as u64;
                }
            }
        }
        "reject" => {
            for _ in 0..passes {
                for p in &packets {
                    assert!(black_box(Message::from_vec(black_box(p))).is_err());
                    digest += 1;
                }
            }
        }
        _ => unreachable!(),
    }
    let ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    assert!(mode != "drop" || owned.is_empty());
    println!(
        r#"{{"units":{units},"bytes":{bytes},"digest":{digest},"encoded":{size},"kernel_ns":{ns}}}"#
    );
}
