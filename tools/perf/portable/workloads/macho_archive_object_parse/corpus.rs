use std::{fs, path::Path};

pub const OBJECTS: usize = 9;
pub const ARCHIVES: usize = 3;
pub const NEGATIVES: usize = 128;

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

fn word(b: &mut [u8], at: usize, n: usize) {
    b[at..at + 4].copy_from_slice(&u32::try_from(n).unwrap().to_le_bytes());
}
fn wide(b: &mut [u8], at: usize, n: usize) {
    b[at..at + 8].copy_from_slice(&(n as u64).to_le_bytes());
}
fn name(b: &mut [u8], at: usize, s: &str) {
    b[at..at + s.len()].copy_from_slice(s.as_bytes());
}

struct Object {
    bytes: Vec<u8>,
    definitions: Vec<String>,
}

const SEGMENT: usize = 72 + 4 * 80;
fn object(rng: &mut SplitMix64, id: usize, segments: usize, syms: usize, span: usize) -> Object {
    let table = 32 + segments * SEGMENT;
    let build = table + 24;
    let data = (build + 24).next_multiple_of(64);
    let relocs = data + 4 * segments * span;
    let symoff = relocs + 8 * segments;
    let strings = symoff + syms * 16;
    let mut b = vec![0; strings + 1];
    let mut definitions = Vec::new();
    word(&mut b, 0, 0xfeedfacf);
    word(&mut b, 4, 0x0100000c);
    word(&mut b, 12, 1);
    word(&mut b, 16, segments + 2);
    word(&mut b, 20, build + 24 - 32);
    for j in 0..segments {
        let c = 32 + j * SEGMENT;
        let seg = format!("__SEG{j:02}");
        word(&mut b, c, 25);
        word(&mut b, c + 4, SEGMENT);
        name(&mut b, c + 8, &seg);
        wide(&mut b, c + 24, j * 4 * span);
        wide(&mut b, c + 32, 4 * span);
        wide(&mut b, c + 40, data + j * 4 * span);
        wide(&mut b, c + 48, 4 * span);
        word(&mut b, c + 56, 7);
        word(&mut b, c + 60, 3);
        word(&mut b, c + 64, 4);
        for k in 0..4 {
            let at = c + 72 + k * 80;
            let base = (4 * j + k) * span;
            name(&mut b, at, &format!("__part{k}"));
            name(&mut b, at + 16, &seg);
            wide(&mut b, at + 32, base);
            wide(&mut b, at + 40, span);
            word(&mut b, at + 48, data + base);
            word(&mut b, at + 52, 6);
            if k == 0 {
                word(&mut b, at + 56, relocs + 8 * j);
                word(&mut b, at + 60, 1);
                word(&mut b, relocs + 8 * j + 4, 0x0e000003);
            }
            if k == 3 {
                word(&mut b, at + 64, 0x02000000);
            }
        }
    }
    word(&mut b, table, 2);
    word(&mut b, table + 4, 24);
    word(&mut b, table + 8, symoff);
    word(&mut b, table + 12, syms);
    word(&mut b, table + 16, strings);
    word(&mut b, build, 50);
    word(&mut b, build + 4, 24);
    word(&mut b, build + 8, 1);
    word(&mut b, build + 12, 0x0e0400);
    word(&mut b, build + 16, 0x0f0000);
    for chunk in b[data..relocs].chunks_exact_mut(8) {
        chunk.copy_from_slice(&rng.next().to_le_bytes());
    }
    for i in 0..syms {
        let row = symoff + i * 16;
        let off = b.len() - strings;
        word(&mut b, row, off);
        let kind = [0x0f, 0x0e, 0x24, 0x01][i % 4];
        b[row + 4] = kind;
        let v = rng.next();
        if kind != 1 {
            let s = (v as usize) % (4 * segments);
            b[row + 5] = (s + 1) as u8;
            wide(&mut b, row + 8, s * span + (i * 8) % span);
        } else if v & 1 == 1 {
            b[row + 6] = 0x40;
        }
        let symbol = format!("_s{:08x}_{id:02}_{i:04x}", v as u32);
        b.extend_from_slice(symbol.as_bytes());
        b.push(0);
        if kind == 0x0f {
            definitions.push(symbol);
        }
    }
    b.resize(b.len().next_multiple_of(64), 0);
    let size = b.len() - strings;
    word(&mut b, table + 20, size);
    Object {
        bytes: b,
        definitions,
    }
}

fn member(out: &mut Vec<u8>, name: &str, data: &[u8], align: usize) {
    let n = (60 + name.len()).next_multiple_of(align) - 60;
    let tag = format!("#1/{n}");
    let size = n + data.len();
    let header = format!("{tag:<16}0           0     0     644     {size:<10}\x60\n");
    assert_eq!(header.len(), 60);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(name.as_bytes());
    out.resize(out.len() + n - name.len(), 0);
    out.extend_from_slice(data);
}

fn archive(objects: &[Object], id: usize) -> Vec<u8> {
    let mut body = Vec::new();
    let mut rows = Vec::new();
    let runtime = objects.len() == 1;
    let align = if runtime { 8 } else { 64 };
    for (i, obj) in objects.iter().enumerate() {
        for sym in &obj.definitions {
            rows.push((sym, body.len()));
        }
        let name = if runtime {
            "runtime.o".to_owned()
        } else {
            format!("arm64-{id}-{i}-extended-member.o")
        };
        member(&mut body, &name, &obj.bytes, align);
    }
    rows.sort();
    let len = rows.len() * 8;
    let size: usize = rows.iter().map(|(s, _)| s.len() + 1).sum();
    let first = (96 + len + size).next_multiple_of(align);
    let mut index = vec![0; first - 88];
    word(&mut index, 0, len);
    word(&mut index, len + 4, size);
    let mut pos = 0;
    for (i, (s, at)) in rows.iter().enumerate() {
        word(&mut index, 4 + i * 8, pos);
        word(&mut index, 8 + i * 8, first + at);
        name(&mut index, 8 + len + pos, s);
        pos += s.len() + 1;
    }
    let mut out = b"!<arch>\n".to_vec();
    member(&mut out, "__.SYMDEF SORTED", &index, 8);
    assert_eq!(out.len(), first);
    out.extend_from_slice(&body);
    out
}

pub fn generate(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut rng = SplitMix64(0x4d414348);
    let mut objects = Vec::new();
    for i in 0..8 {
        let obj = object(&mut rng, i, 16, 16384, 5760);
        fs::write(dir.join(format!("object-{i}")), &obj.bytes)?;
        objects.push(obj);
    }
    for (id, group) in objects.chunks(4).enumerate() {
        fs::write(dir.join(format!("archive-{id}")), archive(group, id))?;
    }
    let small = object(&mut rng, 8, 1, 80, 64);
    fs::write(dir.join("object-8"), &small.bytes)?;
    let runtime = archive(std::slice::from_ref(&small), 2);
    fs::write(dir.join("archive-2"), &runtime)?;
    for i in 0..NEGATIVES {
        let j = i % 16;
        let mut b = if i < 64 {
            small.bytes.clone()
        } else {
            runtime.clone()
        };
        let beyond = b.len() + 1 + j;
        match i / 16 {
            0 => word(&mut b, 0, 0xdead0000 + j),
            1 => word(&mut b, 36, beyond),
            2 => word(&mut b, 32 + 72 + 48, beyond),
            3 => word(&mut b, 32 + SEGMENT + 16, beyond),
            4 => b.truncate(8 + 44 + j),
            5 => word(&mut b, 88, 20 * 8 + 1 + 8 * j),
            6 => word(&mut b, 96 + j * 8, beyond),
            7 => {
                let at = 92 + j * 8;
                b[at..at + 16].rotate_left(8);
            }
            _ => unreachable!(),
        }
        fs::write(dir.join(format!("reject-{i}")), b)?;
    }
    Ok(())
}
