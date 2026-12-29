use std::{fs, io, path::Path};

pub const VALID: usize = 28;
pub const COUNT: usize = VALID + 4;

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

fn u16_at(b: &mut [u8], at: usize, x: u16) {
    b[at..at + 2].copy_from_slice(&x.to_le_bytes());
}
fn u32_at(b: &mut [u8], at: usize, x: u32) {
    b[at..at + 4].copy_from_slice(&x.to_le_bytes());
}
fn u64_at(b: &mut [u8], at: usize, x: u64) {
    b[at..at + 8].copy_from_slice(&x.to_le_bytes());
}

struct Image {
    data: Vec<u8>,
    names: Vec<u8>,
    shoff: usize,
    base: u64,
    pos: usize,
}

impl Image {
    fn section(
        &mut self,
        i: usize,
        name: &str,
        kind: u32,
        flags: u64,
        align: usize,
        stride: u64,
        link: u32,
        info: u32,
        size: usize,
    ) -> usize {
        let at = self.shoff + 64 * i;
        let off = self.pos.next_multiple_of(align);
        self.pos = off + size;
        assert!(self.pos <= self.shoff);
        u32_at(&mut self.data, at, self.names.len() as u32);
        self.names.extend_from_slice(name.as_bytes());
        self.names.push(0);
        u32_at(&mut self.data, at + 4, kind);
        u64_at(&mut self.data, at + 8, flags);
        if flags & 2 != 0 && self.base != 0 {
            u64_at(&mut self.data, at + 16, self.base + off as u64);
        }
        u64_at(&mut self.data, at + 24, off as u64);
        u64_at(&mut self.data, at + 32, size as u64);
        u32_at(&mut self.data, at + 40, link);
        u32_at(&mut self.data, at + 44, info);
        u64_at(&mut self.data, at + 48, align as u64);
        u64_at(&mut self.data, at + 56, stride);
        off
    }

    fn segment(&mut self, i: usize, kind: u32, flags: u32, off: usize, len: usize, align: u64) {
        let at = 64 + i * 56;
        u32_at(&mut self.data, at, kind);
        u32_at(&mut self.data, at + 4, flags);
        let va = self.base + off as u64;
        for (j, v) in [off as u64, va, va, len as u64, len as u64, align]
            .into_iter()
            .enumerate()
        {
            u64_at(&mut self.data, at + 8 + 8 * j, v);
        }
    }
}

fn image(rng: &mut SplitMix64, size: usize, machine: u16, kind: u16, id: usize) -> Vec<u8> {
    let pie = kind == 3;
    let reloc = kind == 1;
    let base = if reloc { 0 } else { 0x400000 };
    let phnum = if reloc {
        0
    } else if pie {
        3
    } else {
        2
    };
    let shnum = if pie { 9 } else { 7 };
    let shoff = size - 64 * shnum;
    let mut x = Image {
        data: vec![0; size],
        names: vec![0],
        shoff,
        base,
        pos: 64 + 56 * phnum,
    };
    x.data[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    u16_at(&mut x.data, 16, kind);
    u16_at(&mut x.data, 18, machine);
    u32_at(&mut x.data, 20, 1);
    u64_at(&mut x.data, 32, if reloc { 0 } else { 64 });
    u64_at(&mut x.data, 40, shoff as u64);
    for (j, v) in [64, 56, phnum, 64, shnum, 6].into_iter().enumerate() {
        u16_at(&mut x.data, 52 + 2 * j, v as u16);
    }
    let count = if size >= 4 << 20 { 50_000 } else { size / 256 };
    let text_len = size - count * (48 + 27) - 2048;
    let text = x.section(1, ".text", 1, 6, 16, 0, 0, 0, text_len);
    assert!(text_len >= 8 * count);
    for chunk in x.data[text..text + text_len].chunks_mut(8) {
        chunk.copy_from_slice(&rng.next().to_le_bytes()[..chunk.len()]);
    }
    if !reloc {
        u64_at(&mut x.data, 24, base + text as u64);
        x.segment(0, 1, 5, 0, size, 4096);
    }
    let sym = x.section(2, ".symtab", 2, 0, 8, 24, 3, 1, (count + 1) * 24);
    let strings = x.section(3, ".strtab", 3, 0, 1, 0, 0, 0, 1 + 27 * count);
    let rela = x.section(4, ".rela.text", 4, 64, 8, 24, 2, 1, count * 24);
    for j in 0..count {
        let p = sym + (j + 1) * 24;
        let name = format!("sym_{j:05}_{:016x}", rng.next());
        let index = 1 + j * 27;
        x.data[strings + index..strings + index + 26].copy_from_slice(name.as_bytes());
        u32_at(&mut x.data, p, index as u32);
        x.data[p + 4] = if j % 7 == 0 { 0x22 } else { 0x12 };
        u16_at(&mut x.data, p + 6, 1);
        let value = (if reloc { 0 } else { base + text as u64 }) + (j * 8) as u64;
        u64_at(&mut x.data, p + 8, value);
        u64_at(&mut x.data, p + 16, 1 + (rng.next() & 7));
        let q = rela + j * 24;
        u64_at(&mut x.data, q, value);
        let typ = if machine == 183 { 257 } else { 1 };
        u64_at(&mut x.data, q + 8, ((j + 1) as u64) << 32 | typ);
        u64_at(&mut x.data, q + 16, (rng.next() as i16 as i64) as u64);
    }
    let note = x.section(5, ".note.gnu.build-id", 7, 2, 4, 0, 0, 0, 36);
    u32_at(&mut x.data, note, 4);
    u32_at(&mut x.data, note + 4, 20);
    u32_at(&mut x.data, note + 8, 3);
    x.data[note + 12..note + 16].copy_from_slice(b"GNU\0");
    for b in &mut x.data[note + 16..note + 36] {
        *b = rng.next() as u8;
    }
    if !reloc {
        x.segment(1, 4, 4, note, 36, 4);
    }
    if pie {
        let libs = b"\0libc.so.6\0libm.so.6\0";
        let names = x.section(7, ".dynstr", 3, 2, 1, 0, 0, 0, libs.len());
        x.data[names..names + libs.len()].copy_from_slice(libs);
        let entries = [
            (1, 1),
            (1, 11),
            (5, base + names as u64),
            (10, libs.len() as u64),
            (0x6ffffffb, 0x08000000),
            (0, 0),
        ];
        let dyns = x.section(8, ".dynamic", 6, 2, 8, 16, 7, 0, 16 * entries.len());
        for (j, (tag, val)) in entries.into_iter().enumerate() {
            u64_at(&mut x.data, dyns + 16 * j, tag);
            u64_at(&mut x.data, dyns + 16 * j + 8, val);
        }
        x.segment(2, 2, 4, dyns, 16 * entries.len(), 8);
    }
    let n = x.names.len() + ".shstrtab\0".len();
    let names = x.section(6, ".shstrtab", 3, 0, 1, 0, 0, 0, n);
    x.data[names..names + n].copy_from_slice(&x.names);
    match id.checked_sub(VALID) {
        None => (),
        Some(0) => x.data[0] = 0,
        Some(1) => u64_at(&mut x.data, 40, shoff as u64 + 8),
        Some(2) => {
            u64_at(&mut x.data, shoff + 6 * 64 + 24, strings as u64);
            u64_at(&mut x.data, shoff + 6 * 64 + 32, 1);
        }
        Some(3) => u64_at(&mut x.data, shoff + 5 * 64 + 32, 35),
        Some(_) => unreachable!(),
    }
    x.data
}

pub fn generate(dir: &Path) -> io::Result<()> {
    let mut rng = SplitMix64(0x454c4636);
    let kib = [
        64, 128, 256, 512, 1024, 1024, 1024, 1024, 1024, 1024, 1024, 2048, 4096, 16384,
    ];
    fs::create_dir_all(dir)?;
    for i in 0..COUNT {
        let j = i % kib.len();
        let size = if i < VALID { kib[j] } else { 1056 };
        let machine = if i < kib.len() || i == VALID || i == VALID + 2 {
            62
        } else {
            183
        };
        let kind = if i >= VALID { 3 } else { [1, 3, 2][j % 3] };
        fs::write(
            dir.join(format!("elf-{i:02}.bin")),
            image(&mut rng, size * 1024, machine, kind, i),
        )?;
    }
    Ok(())
}
