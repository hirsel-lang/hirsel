use super::{save, value, Data};
use std::collections::BTreeMap;
use std::fs::write;

struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

fn strings(path: String, data: &[Vec<u8>]) {
    let mut bytes = vec![];
    for s in data {
        bytes.extend((s.len() as u32).to_le_bytes());
        bytes.extend(s);
    }
    write(path, bytes).unwrap();
}

pub fn generate() {
    let mut rng = SplitMix(0x52414458);
    for profile in ["paths", "binary", "short"] {
        let n = if profile == "short" { 16384 } else { 65536 };
        let mut keys = Vec::with_capacity(n);
        let mut groups = vec![];
        for g in 0..n / 64 {
            let prefix = match profile {
                "paths" => {
                    let mut p = format!("/site{:02x}", g % 32);
                    for _ in 2..2 + rng.next() % 9 {
                        p.push_str(&format!("/segment-{:04x}", rng.next() % 256));
                    }
                    p.push_str(&format!("/item{g:04x}"));
                    p.into_bytes()
                }
                "binary" if g == 0 => vec![0; 256],
                "binary" => {
                    let mut b = (g as u16).to_be_bytes().to_vec();
                    b.extend((2..16).map(|_| rng.next() as u8));
                    b
                }
                _ => format!("id{g:02x}").into_bytes(),
            };
            for i in 0..64 {
                let mut k = prefix.clone();
                if i != 0 {
                    match profile {
                        "paths" => {
                            k.extend(format!("-{i:02x}-").as_bytes());
                            let len = k.len() + rng.next() as usize % (161 - k.len());
                            k.extend((k.len()..len).map(|_| b'a' + (rng.next() % 26) as u8));
                        }
                        "binary" => {
                            k.push(i);
                            let len = if g == 0 {
                                320
                            } else {
                                17 + rng.next() as usize % 48
                            };
                            k.extend((k.len()..len).map(|_| rng.next() as u8));
                        }
                        _ => k.extend(format!("{i:02x}").as_bytes()),
                    }
                }
                keys.push(k);
            }
            groups.push(prefix);
        }
        keys.push(vec![]);
        for i in (1..keys.len()).rev() {
            keys.swap(i, rng.next() as usize % (i + 1));
        }
        let mut ops = Vec::with_capacity(500000);
        for _ in 0..500000 {
            let id = (rng.next() % keys.len() as u64) as u32;
            let tag = match rng.next() % 100 {
                0..=19 => 0,
                20..=54 => 1,
                55..=84 => 2,
                _ => 3,
            };
            ops.push((id << 2) | tag);
        }
        let mut queries = vec![
            vec![],
            vec![255; 4],
            groups[0].clone(),
            groups[0][..groups[0].len() - 1].to_vec(),
        ];
        while queries.len() < 32768 {
            let key = &keys[rng.next() as usize % n];
            let mut p = groups[rng.next() as usize % groups.len()].clone();
            match rng.next() % 8 {
                0 => p.push(255),
                1 => p = key.clone(),
                2 if key.len() > 4 => p = key[..key.len() - 1].to_vec(),
                _ => (),
            }
            queries.push(p);
        }
        strings(format!("{profile}.keys"), &keys);
        strings(format!("{profile}.queries"), &queries);
        write(
            format!("{profile}.ops"),
            ops.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(),
        )
        .unwrap();
        let data = Data::load(profile);
        for text in [false, true] {
            model(&data, profile, text);
        }
    }
}

fn model(d: &Data, profile: &str, text: bool) {
    let mut tree = BTreeMap::new();
    let mut out = vec![];
    for (i, key) in d.keys.iter().enumerate() {
        let old = tree.insert(key.as_slice(), value(i + 1, text));
        assert!(old.is_none());
        out.push(old.unwrap_or(0));
    }
    let kind = if text { "string" } else { "u64" };
    let emit =
        |phase: &str, words: &[u64]| save(&format!("{profile}-{kind}-{phase}.expected"), words);
    out.push(tree.len() as u64);
    emit("build", &out);
    for (name, limit) in [("full", usize::MAX), ("stop16", 16)] {
        out.clear();
        for p in &d.queries {
            let start = out.len();
            for (_, v) in tree
                .range(p.as_slice()..)
                .take_while(|(k, _)| k.starts_with(p))
                .take(limit)
            {
                out.push(*v);
            }
            out.push((out.len() - start) as u64);
        }
        out.push(tree.len() as u64);
        emit(name, &out);
    }
    for phase in ["built", "updated"] {
        if phase == "updated" {
            out.clear();
            for (j, &op) in d.ops.iter().enumerate() {
                let i = (op >> 2) as usize;
                let key = d.keys[i].as_slice();
                let result = match op & 3 {
                    0 => tree.insert(key, value(d.keys.len() + j + 1, text)),
                    1 => tree.get(key).copied(),
                    2 => {
                        let q = &d.extended[i];
                        let best = (0..=q.len())
                            .rev()
                            .find_map(|len| tree.get(&q[..len]).map(|v| (len, *v)));
                        out.push(best.map_or(0, |(len, _)| len as u64));
                        best.map(|(_, v)| v)
                    }
                    _ => tree.remove(key),
                };
                out.push(result.unwrap_or(0));
            }
            out.push(tree.len() as u64);
            emit("mixed", &out);
        }
        out.clear();
        out.extend(tree.values().copied());
        out.push(tree.len() as u64);
        for k in &d.keys {
            out.push(tree.get(k.as_slice()).copied().unwrap_or(0));
        }
        for p in &d.queries {
            out.push(
                tree.range(p.as_slice()..)
                    .take_while(|(k, _)| k.starts_with(p))
                    .count() as u64,
            );
        }
        emit(phase, &out);
    }
}
