use ipnet::{Ipv4Net, Ipv6Net};
use prefix_trie::{Prefix, PrefixMap};
use std::fs::{metadata, read, read_to_string, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Instant;

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| metadata(format!("{d}/perf.ctl")).is_ok()) else {
        return;
    };
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(format!("{dir}/perf.ctl"))
        .unwrap();
    ctl.write_all(command.as_bytes()).unwrap();
    drop(ctl);
    let mut got = [0u8; 5];
    File::open(format!("{dir}/perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert!(&got == b"ack\n\0");
}

fn timed(dir: Option<&String>, f: impl FnOnce()) -> u128 {
    perf_ctl(dir, "enable\n");
    let start = Instant::now();
    f();
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir, "disable\n");
    ns
}

fn text(
    family: &str,
    action: &str,
    count: usize,
    dir: Option<&String>,
    out: &mut Vec<u8>,
) -> (usize, u128) {
    let kind = if action == "invalid" {
        "invalid"
    } else {
        "valid"
    };
    let raw = read_to_string(format!("{family}-{kind}.txt")).unwrap();
    let lines: Vec<_> = raw.lines().collect();
    let ops = lines.len() * count;
    if action == "format" {
        let values: Vec<_> = lines.iter().map(|s| s.parse::<IpAddr>().unwrap()).collect();
        let mut results = Vec::with_capacity(ops);
        let ns = timed(dir, || {
            for _ in 0..count {
                for a in &values {
                    results.push(a.to_string());
                }
            }
        });
        for s in results {
            out.extend(s.as_bytes());
            out.push(10);
        }
        (ops, ns)
    } else {
        let mut results = Vec::with_capacity(ops);
        let ns = timed(dir, || {
            for _ in 0..count {
                for s in &lines {
                    results.push(s.parse::<IpAddr>());
                }
            }
        });
        for x in results {
            match x {
                Ok(IpAddr::V4(a)) => {
                    out.push(4);
                    out.extend(a.octets());
                }
                Ok(IpAddr::V6(a)) => {
                    out.push(6);
                    out.extend(a.octets());
                }
                Err(_) => out.push(0),
            }
        }
        (ops, ns)
    }
}

fn routes<P: Prefix + Copy>(
    family: &str,
    action: &str,
    count: usize,
    dir: Option<&String>,
    out: &mut Vec<u8>,
    net: impl Fn(&[u8], u8) -> P,
    width: u8,
) -> (usize, u128) {
    let order = match action {
        "sorted" | "small" => action,
        "private-build" | "private-lookup" => "private-build",
        _ => "shuffled",
    };
    let data = read(format!("{family}-{order}.bin")).unwrap();
    let rows: Vec<_> = data
        .chunks_exact(21)
        .map(|a| {
            (
                net(a, a[16]),
                u32::from_le_bytes(a[17..].try_into().unwrap()),
            )
        })
        .collect();
    let build = || {
        let mut t = PrefixMap::new();
        for &(key, id) in &rows {
            t.insert(key, id);
        }
        t
    };
    if matches!(action, "sorted" | "shuffled" | "small" | "private-build") {
        let mut maps = Vec::with_capacity(count);
        let ns = timed(dir, || {
            for _ in 0..count {
                maps.push(build());
            }
        });
        for t in maps {
            assert_eq!(t.len(), rows.len());
            for (p, _) in &rows {
                out.extend(t.get(p).unwrap().to_le_bytes());
            }
        }
        return (count * rows.len(), ns);
    }
    let mut t = build();
    let queries = |name: &str| {
        read(format!("{family}-{name}.bin"))
            .unwrap()
            .chunks_exact(16)
            .map(|a| net(a, width))
            .collect::<Vec<_>>()
    };
    let lpm = |table: &PrefixMap<P, u32>, key: &P| table.get_lpm(key).map_or(0, |(_, v)| *v);
    if action == "remove" {
        assert_eq!(count, 1);
        let mut old = Vec::with_capacity(10000);
        let ns = timed(dir, || {
            for (p, _) in &rows[..10000] {
                old.push(t.remove(p).unwrap());
            }
        });
        assert_eq!(t.len(), rows.len() - 10000);
        for id in old {
            out.extend(id.to_le_bytes());
        }
        for name in ["uniform", "zipf"] {
            for q in queries(name) {
                out.extend(lpm(&t, &q).to_le_bytes());
            }
        }
        return (10000, ns);
    }
    let stream = action.trim_end_matches("-chain");
    let q = queries(stream);
    if stream == "zipf" {
        t.insert(net(&[0; 16], 0), u32::MAX);
    }
    let mut ids = Vec::with_capacity(count * q.len());
    let ns = timed(dir, || {
        for _ in 0..count {
            if action.ends_with("-chain") {
                let mut last = 0;
                for i in 0..q.len() {
                    last = lpm(&t, &q[(i ^ last as usize) & (q.len() - 1)]);
                    ids.push(last);
                }
            } else {
                for key in &q {
                    ids.push(lpm(&t, key));
                }
            }
        }
    });
    for id in ids {
        out.extend(id.to_le_bytes());
    }
    (count * q.len(), ns)
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if let Some(data) = args.get(5) {
        std::env::set_current_dir(data).unwrap();
    }
    let (family, action) = args[2].split_once('-').unwrap();
    let count = args[3].parse().unwrap();
    let dir = args.get(4);
    let mut bytes = Vec::new();
    let (ops, ns) = if matches!(action, "valid" | "invalid" | "format") {
        text(family, action, count, dir, &mut bytes)
    } else if family == "v4" {
        routes(
            family,
            action,
            count,
            dir,
            &mut bytes,
            |a, n| {
                Ipv4Net::new(
                    Ipv4Addr::from(u32::from_le_bytes(a[..4].try_into().unwrap())),
                    n,
                )
                .unwrap()
            },
            32,
        )
    } else {
        routes(
            family,
            action,
            count,
            dir,
            &mut bytes,
            |a, n| {
                Ipv6Net::new(
                    Ipv6Addr::from(u128::from_le_bytes(a[..16].try_into().unwrap())),
                    n,
                )
                .unwrap()
            },
            128,
        )
    };
    if args[1] == "log" {
        std::io::stdout().write_all(&bytes).unwrap();
    } else {
        let sum = bytes
            .iter()
            .fold(0u64, |acc, &b| acc.wrapping_mul(31).wrapping_add(b as u64));
        println!("{{\"ops\":{ops},\"kernel_ns\":{ns},\"digest\":\"{sum:016x}\"}}");
    }
}
