mod corpus;
use radix_trie::{Trie, TrieCommon};
use std::fs::{metadata, read, write, File, OpenOptions};
use std::io::{Read, Write};
use std::time::Instant;

fn save(path: &str, words: &[u64]) {
    write(
        path,
        words
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<_>>(),
    )
    .unwrap();
}
fn strings(file: String) -> Vec<Vec<u8>> {
    let buf = read(file).unwrap();
    let mut b = buf.as_slice();
    let mut out = vec![];
    while !b.is_empty() {
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        out.push(b[4..4 + n].to_vec());
        b = &b[4 + n..];
    }
    out
}

struct Data {
    keys: Vec<Vec<u8>>,
    extended: Vec<Vec<u8>>,
    queries: Vec<Vec<u8>>,
    ops: Vec<u32>,
}
impl Data {
    fn load(profile: &str) -> Self {
        let keys = strings(format!("{profile}.keys"));
        let extended = keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let mut q = k.clone();
                if i % 4 != 0 {
                    q.extend(b"/more");
                }
                q
            })
            .collect();
        Self {
            keys,
            extended,
            queries: strings(format!("{profile}.queries")),
            ops: read(format!("{profile}.ops"))
                .unwrap()
                .chunks_exact(4)
                .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
                .collect(),
        }
    }
}
trait Item {
    fn make(id: usize) -> Self;
    fn word(&self) -> u64;
}
impl Item for u64 {
    fn make(id: usize) -> Self {
        id as u64
    }
    fn word(&self) -> u64 {
        *self
    }
}
impl Item for String {
    fn make(id: usize) -> Self {
        format!("{id:08}")
    }
    fn word(&self) -> u64 {
        u64::from_le_bytes(self.as_bytes().try_into().unwrap())
    }
}
fn value(id: usize, text: bool) -> u64 {
    if text {
        String::make(id).word()
    } else {
        id as u64
    }
}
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
fn build<V: Item>(
    tree: &mut Trie<Vec<u8>, V>,
    keys: &mut Vec<Vec<u8>>,
    values: &mut Vec<V>,
    out: &mut Vec<u64>,
) {
    while let Some(key) = keys.pop() {
        let old = tree.insert(key, values.pop().unwrap());
        out.push(old.as_ref().map_or(0, Item::word));
    }
}
fn mixed<V: Item>(
    tree: &mut Trie<Vec<u8>, V>,
    d: &Data,
    keys: &mut Vec<Vec<u8>>,
    values: &mut Vec<V>,
    out: &mut Vec<u64>,
) {
    for &op in &d.ops {
        let i = (op >> 2) as usize;
        let result = match op & 3 {
            0 => tree
                .insert(keys.pop().unwrap(), values.pop().unwrap())
                .as_ref()
                .map_or(0, Item::word),
            1 => tree.get(&d.keys[i]).map_or(0, Item::word),
            2 => match tree.get_ancestor(&d.extended[i]) {
                Some(a) => {
                    out.push(a.key().unwrap().len() as u64);
                    a.value().unwrap().word()
                }
                None => {
                    out.push(0);
                    0
                }
            },
            _ => tree.remove(&d.keys[i]).as_ref().map_or(0, Item::word),
        };
        out.push(result);
    }
}
fn scan<V: Item>(tree: &Trie<Vec<u8>, V>, p: &[u8], limit: usize, out: &mut Vec<u64>) {
    let mut n = 0;
    if let Some(sub) = tree.get_raw_descendant(p) {
        for v in sub.values().take(limit) {
            out.push(v.word());
            n += 1;
        }
    }
    out.push(n);
}
fn check(path: &str, out: &[u64]) -> u64 {
    let bytes = read(format!("{path}.expected")).unwrap();
    assert_eq!(bytes.len(), out.len() * 8, "{path} length");
    let mut hash = 0u64;
    for (i, (&word, b)) in out.iter().zip(bytes.chunks_exact(8)).enumerate() {
        assert_eq!(word.to_le_bytes(), b, "{path} word {i}");
        hash = hash.wrapping_mul(31).wrapping_add(word);
    }
    hash
}
fn run<V: Item>(d: &Data, root: &str, phase: &str, dir: Option<&String>, audit: bool) {
    let mut tree = Trie::new();
    let mut keys = d.keys.clone();
    keys.reverse();
    let mut values: Vec<V> = (1..=keys.len()).rev().map(V::make).collect();
    let mut out = Vec::with_capacity(4000000);
    if phase != "build" {
        build(&mut tree, &mut keys, &mut values, &mut out);
        out.clear();
    }
    if phase == "mixed" {
        for (j, &op) in d.ops.iter().enumerate().rev() {
            if op & 3 == 0 {
                keys.push(d.keys[(op >> 2) as usize].clone());
                values.push(V::make(d.keys.len() + j + 1));
            }
        }
    }
    let units = match phase {
        "build" => d.keys.len(),
        "mixed" => d.ops.len(),
        _ => d.queries.len(),
    };
    let limit = if phase == "stop16" { 16 } else { usize::MAX };
    perf_ctl(dir, "enable\n");
    let start = Instant::now();
    match phase {
        "build" => build(&mut tree, &mut keys, &mut values, &mut out),
        "mixed" => mixed(&mut tree, d, &mut keys, &mut values, &mut out),
        "full" | "stop16" => {
            for q in &d.queries {
                scan(&tree, q, limit, &mut out);
            }
        }
        _ => panic!("bad phase"),
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir, "disable\n");
    out.push(tree.len() as u64);
    let mut digest = check(&format!("{root}-{phase}"), &out);
    let words = out.len();
    if matches!(phase, "build" | "mixed") {
        out.clear();
        if audit {
            assert!(tree.keys().zip(tree.keys().skip(1)).all(|(a, b)| a < b));
        }
        scan(&tree, b"", usize::MAX, &mut out);
        for k in &d.keys {
            out.push(tree.get(k).map_or(0, Item::word));
        }
        for q in &d.queries {
            out.push(tree.get_raw_descendant(q).map_or(0, |t| t.len()) as u64);
        }
        let state = if phase == "build" { "built" } else { "updated" };
        digest = digest
            .wrapping_mul(31)
            .wrapping_add(check(&format!("{root}-{state}"), &out));
    }
    println!(
        "{{\"ops\":{units},\"words\":{words},\"digest\":\"{digest:016x}\",\"kernel_ns\":{ns}}}"
    );
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "generate" {
        corpus::generate();
        return;
    }
    let d = Data::load(&a[2]);
    for phase in ["build", "mixed", "full", "stop16"] {
        if a[1] != phase && a[1] != "audit" {
            continue;
        }
        let root = format!("{}-{}", a[2], a[3]);
        match a[3].as_str() {
            "u64" => run::<u64>(&d, &root, phase, a.get(4), a[1] == "audit"),
            "string" => run::<String>(&d, &root, phase, a.get(4), a[1] == "audit"),
            _ => panic!("bad kind"),
        }
    }
}
