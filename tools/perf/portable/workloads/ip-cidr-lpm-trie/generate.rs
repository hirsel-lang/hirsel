use std::collections::BTreeSet;
use std::fs::write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn bits(&mut self, width: u8) -> u128 {
        ((self.next() as u128) << 64 | self.next() as u128) >> (128 - width)
    }
    fn index(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn table(r: &mut SplitMix64, family: u8, width: u8, count: usize, lengths: &[u8]) {
    let mut keys = BTreeSet::new();
    let mut routes = Vec::<(u128, u8, u32)>::new();
    while routes.len() < count {
        let n = lengths[r.index(lengths.len())];
        let mut a = r.bits(width);
        if n == 8 {
            a &= 0xf0000000;
        }
        if n != 8 && !routes.is_empty() && r.index(4) != 0 {
            let (base, bits, _) = routes[r.index(routes.len())];
            let common = bits.min(n - 1);
            let host = (1u128 << (width - common)) - 1;
            a = (base & !host) | (a & host);
        }
        a &= u128::MAX << (width - n);
        if keys.insert((a, n)) {
            routes.push((a, n, routes.len() as u32 + 1));
        }
    }
    let save = |kind, rows: &[(u128, u8, u32)]| {
        let mut bytes = vec![];
        for &(a, n, id) in rows {
            bytes.extend(a.to_le_bytes());
            bytes.push(n);
            bytes.extend(id.to_le_bytes());
        }
        write(format!("v{family}-{kind}.bin"), bytes).unwrap();
    };
    routes.sort_unstable();
    save("sorted", &routes);
    for i in (1..routes.len()).rev() {
        let j = r.index(i + 1);
        routes.swap(i, j);
    }
    save("shuffled", &routes);
    save("small", &routes[..64]);
    // Integer inverse CDF for Zipf(1) over 1024 hot destinations.
    let mut total = 0u64;
    let cdf: Vec<_> = (1..=1024)
        .map(|k| {
            total += (1u64 << 40) / k;
            total
        })
        .collect();
    for stream in ["uniform", "zipf"] {
        let mut bytes = vec![];
        for _ in 0..65536 {
            let k = if stream == "uniform" {
                r.index(count)
            } else {
                let x = r.next() % total;
                cdf.partition_point(|&v| v <= x)
            };
            let (a, bits, _) = routes[k];
            let suffix = r.bits(width);
            let address = if r.index(5) == 0 {
                suffix
            } else {
                a | (suffix & ((1u128 << (width - bits)) - 1))
            };
            bytes.extend(address.to_le_bytes());
        }
        write(format!("v{family}-{stream}.bin"), bytes).unwrap();
    }
}

// Keep the first octet fixed. All queries land inside a stored /24.
fn private_table(r: &mut SplitMix64) {
    let mut keys = BTreeSet::new();
    let mut routes = vec![];
    let mut rows = vec![];
    while routes.len() < 1000 {
        let a = 0x0a000000 | (r.bits(32) & 0x00ffff00);
        if keys.insert(a) {
            routes.push(a);
            rows.extend(a.to_le_bytes());
            rows.push(24);
            rows.extend((routes.len() as u32).to_le_bytes());
        }
    }
    write("v4-private-build.bin", rows).unwrap();
    let mut queries = vec![];
    for _ in 0..65536 {
        let a = routes[r.index(routes.len())] | r.bits(8);
        queries.extend(a.to_le_bytes());
    }
    write("v4-private-lookup.bin", queries).unwrap();
}

fn main() {
    let mut r = SplitMix64(0x49504c50);
    table(
        &mut r,
        4,
        32,
        100000,
        &[
            8, 12, 16, 16, 18, 19, 20, 21, 22, 23, 24, 24, 24, 24, 24, 24, 25, 26, 28, 30, 31, 32,
        ],
    );
    table(
        &mut r,
        6,
        128,
        50000,
        &[
            16, 24, 28, 32, 32, 32, 36, 40, 44, 48, 48, 48, 48, 48, 56, 60, 64, 64, 65, 96, 112,
            127, 128,
        ],
    );
    for family in [4, 6] {
        let mut good = String::new();
        let mut bad = String::new();
        for i in 0..4096 {
            let v4 = Ipv4Addr::from(r.next() as u32);
            let v6 = Ipv6Addr::from(match i % 8 {
                0 => v4.to_ipv6_mapped().to_bits(),
                1..=3 => r.bits(128) & !((u64::MAX as u128) << 16),
                _ => r.bits(128),
            });
            let text = if family == 4 {
                v4.to_string()
            } else {
                v6.to_string()
            };
            let invalid = match i % 5 {
                0 => format!("{text}%en0"),
                1 => format!("{text}:"),
                2 => format!("+{text}"),
                3 if family == 4 => format!("0{text}"),
                3 => format!("12345:{text}"),
                _ => format!("{text}.256"),
            };
            assert!(invalid.parse::<IpAddr>().is_err());
            good.push_str(&format!("{text}\n"));
            bad.push_str(&format!("{invalid}\n"));
        }
        write(format!("v{family}-valid.txt"), good).unwrap();
        write(format!("v{family}-invalid.txt"), bad).unwrap();
    }
    private_table(&mut r);
}
