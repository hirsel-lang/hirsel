use std::{fs, path::Path};

pub const SEED: u64 = 0x4352_4454;
pub const SEQ_OPS: usize = 259_000;
pub const CONCURRENT_EDITS: usize = 64_000;
pub const UTF16_QUERIES: usize = 4_096;
pub const CONCURRENT_RECORDS: usize = CONCURRENT_EDITS + UTF16_QUERIES;
pub const OP_BYTES: usize = 16;
pub const TRACE_HEAD: &[u8; 8] = b"CRDT110\0";

#[derive(Clone, Copy)]
pub struct OpRec {
    pub kind: u8,
    pub author: u8,
    pub char_id: u8,
    pub width_bytes: u8,
    pub pos_scalar: u32,
    pub pos_bytes: u32,
    pub pos_utf16: u32,
}

pub struct Trace {
    pub seq: Vec<OpRec>,
    pub conc: Vec<OpRec>,
    pub seq_expected: Vec<u8>,
    pub seq_scalars: u32,
    pub seq_utf16: u32,
    pub conc_expected: Vec<u8>,
    pub conc_scalars: u32,
    pub conc_utf16: u32,
}

#[derive(Clone, Copy)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

pub fn char_str(id: u8) -> &'static str {
    match id {
        0 => "a",
        1 => "e",
        2 => "t",
        3 => "n",
        4 => "r",
        5 => "o",
        6 => " ",
        7 => "\n",
        8 => "é",
        9 => "λ",
        10 => "中",
        _ => "😀",
    }
}

fn char_bytes(id: u8) -> u8 {
    match id {
        0..=7 => 1,
        8 | 9 => 2,
        10 => 3,
        _ => 4,
    }
}

fn char_utf16(id: u8) -> u8 {
    if id >= 11 { 2 } else { 1 }
}

fn pick_char(rng: &mut SplitMix64) -> u8 {
    let r = (rng.next() % 100) as u8;
    if r < 78 {
        r % 8
    } else if r < 89 {
        8 + (r & 1)
    } else if r < 95 {
        10
    } else {
        11
    }
}

fn push_u32(out: &mut Vec<u8>, x: u32) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn read_u32(b: &[u8], at: &mut usize) -> u32 {
    let x = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
    *at += 4;
    x
}

fn push_op(out: &mut Vec<u8>, op: OpRec) {
    out.push(op.kind);
    out.push(op.author);
    out.push(op.char_id);
    out.push(op.width_bytes);
    push_u32(out, op.pos_scalar);
    push_u32(out, op.pos_bytes);
    push_u32(out, op.pos_utf16);
}

fn read_op(b: &[u8], at: &mut usize) -> OpRec {
    let kind = b[*at];
    let author = b[*at + 1];
    let char_id = b[*at + 2];
    let width_bytes = b[*at + 3];
    *at += 4;
    let pos_scalar = read_u32(b, at);
    let pos_bytes = read_u32(b, at);
    let pos_utf16 = read_u32(b, at);
    OpRec {
        kind,
        author,
        char_id,
        width_bytes,
        pos_scalar,
        pos_bytes,
        pos_utf16,
    }
}

struct Region {
    ids: Vec<u8>,
    cursor: usize,
    cursor_bytes: usize,
    cursor_utf16: usize,
}

impl Region {
    fn new() -> Self {
        Self {
            ids: Vec::new(),
            cursor: 0,
            cursor_bytes: 0,
            cursor_utf16: 0,
        }
    }

    fn jump(&mut self, to: usize) {
        self.cursor = to;
        let mut b = 0usize;
        let mut u = 0usize;
        for &id in &self.ids[..to] {
            b += char_bytes(id) as usize;
            u += char_utf16(id) as usize;
        }
        self.cursor_bytes = b;
        self.cursor_utf16 = u;
    }

    fn offsets_at(&self, pos: usize) -> (usize, usize) {
        let mut b = 0usize;
        let mut u = 0usize;
        for &id in &self.ids[..pos] {
            b += char_bytes(id) as usize;
            u += char_utf16(id) as usize;
        }
        (b, u)
    }

    fn to_string(&self) -> String {
        let mut s = String::with_capacity(self.ids.len() * 2);
        for &id in &self.ids {
            s.push_str(char_str(id));
        }
        s
    }
}

pub fn generate(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let mut rng = SplitMix64(SEED);
    let mut raw = Vec::with_capacity(12 + (SEQ_OPS + CONCURRENT_RECORDS) * OP_BYTES + 200_000);
    raw.extend_from_slice(TRACE_HEAD);
    push_u32(&mut raw, SEQ_OPS as u32);

    // 1. 259,000-op sequential typing + backspace trace (automerge-paper scale, ~105 KiB UTF-8)
    // Realistic typing bursts (8..32 chars), backspace runs (2..14 chars), and periodic cursor jumps.
    let mut seq = Region::new();
    let mut seq_done = 0usize;
    while seq_done < SEQ_OPS {
        if seq.ids.len() > 64 && rng.next() % 24 == 0 {
            let to = (rng.next() as usize) % (seq.ids.len() + 1);
            seq.jump(to);
        }
        let do_insert = seq.cursor < 8 || (rng.next() % 100) < 42;
        if do_insert {
            let burst = (8 + (rng.next() as usize % 25)).min(SEQ_OPS - seq_done);
            for _ in 0..burst {
                let id = pick_char(&mut rng);
                let wb = char_bytes(id);
                let wu = char_utf16(id);
                push_op(
                    &mut raw,
                    OpRec {
                        kind: 0,
                        author: 0,
                        char_id: id,
                        width_bytes: wb,
                        pos_scalar: seq.cursor as u32,
                        pos_bytes: seq.cursor_bytes as u32,
                        pos_utf16: seq.cursor_utf16 as u32,
                    },
                );
                seq.ids.insert(seq.cursor, id);
                seq.cursor += 1;
                seq.cursor_bytes += wb as usize;
                seq.cursor_utf16 += wu as usize;
                seq_done += 1;
            }
        } else {
            let burst = (2 + (rng.next() as usize % 13))
                .min(seq.cursor)
                .min(SEQ_OPS - seq_done);
            for _ in 0..burst {
                let pos = seq.cursor - 1;
                let id = seq.ids.remove(pos);
                let wb = char_bytes(id);
                let wu = char_utf16(id);
                seq.cursor -= 1;
                seq.cursor_bytes -= wb as usize;
                seq.cursor_utf16 -= wu as usize;
                push_op(
                    &mut raw,
                    OpRec {
                        kind: 1,
                        author: 0,
                        char_id: id,
                        width_bytes: wb,
                        pos_scalar: seq.cursor as u32,
                        pos_bytes: seq.cursor_bytes as u32,
                        pos_utf16: seq.cursor_utf16 as u32,
                    },
                );
                seq_done += 1;
            }
        }
    }

    // 2. 64,000-op 4-author concurrent interleaved edits + 4,096 UTF-16 offset queries
    // Seed document is "A|B|C|D|". Author a edits strictly before its anchor (base offset = 2 * a).
    push_u32(&mut raw, CONCURRENT_RECORDS as u32);
    let mut regions = [Region::new(), Region::new(), Region::new(), Region::new()];
    let mut edits_done = 0usize;
    let mut queries_done = 0usize;
    let mut step = 0usize;
    while edits_done < CONCURRENT_EDITS || queries_done < UTF16_QUERIES {
        let author = (step % 4) as u8;
        let base = 2usize * (author as usize);
        let r = &mut regions[author as usize];
        step += 1;
        let emit_query = queries_done < UTF16_QUERIES
            && (edits_done == CONCURRENT_EDITS
                || (edits_done > 0 && (step % 16 == 0) && queries_done * 16 <= edits_done));
        if emit_query {
            let rel = if r.ids.is_empty() {
                0
            } else {
                (rng.next() as usize) % (r.ids.len() + 1)
            };
            let (rb, ru) = r.offsets_at(rel);
            push_op(
                &mut raw,
                OpRec {
                    kind: 2,
                    author,
                    char_id: 0,
                    width_bytes: 0,
                    pos_scalar: (base + rel) as u32,
                    pos_bytes: (base + rb) as u32,
                    pos_utf16: (base + ru) as u32,
                },
            );
            queries_done += 1;
        } else {
            if r.ids.len() > 24 && rng.next() % 64 == 0 {
                let to = (rng.next() as usize) % (r.ids.len() + 1);
                r.jump(to);
            }
            let do_insert = r.cursor == 0 || (rng.next() % 100) < 66;
            if do_insert {
                let id = pick_char(&mut rng);
                let wb = char_bytes(id);
                let wu = char_utf16(id);
                push_op(
                    &mut raw,
                    OpRec {
                        kind: 0,
                        author,
                        char_id: id,
                        width_bytes: wb,
                        pos_scalar: (base + r.cursor) as u32,
                        pos_bytes: (base + r.cursor_bytes) as u32,
                        pos_utf16: (base + r.cursor_utf16) as u32,
                    },
                );
                r.ids.insert(r.cursor, id);
                r.cursor += 1;
                r.cursor_bytes += wb as usize;
                r.cursor_utf16 += wu as usize;
            } else {
                let pos = r.cursor - 1;
                let id = r.ids.remove(pos);
                let wb = char_bytes(id);
                let wu = char_utf16(id);
                r.cursor -= 1;
                r.cursor_bytes -= wb as usize;
                r.cursor_utf16 -= wu as usize;
                push_op(
                    &mut raw,
                    OpRec {
                        kind: 1,
                        author,
                        char_id: id,
                        width_bytes: wb,
                        pos_scalar: (base + r.cursor) as u32,
                        pos_bytes: (base + r.cursor_bytes) as u32,
                        pos_utf16: (base + r.cursor_utf16) as u32,
                    },
                );
            }
            edits_done += 1;
        }
    }

    let seq_text = seq.to_string();
    let mut conc_text = String::new();
    let anchors = ["A|", "B|", "C|", "D|"];
    for (i, r) in regions.iter().enumerate() {
        conc_text.push_str(&r.to_string());
        conc_text.push_str(anchors[i]);
    }

    push_u32(&mut raw, seq_text.len() as u32);
    push_u32(&mut raw, seq_text.chars().count() as u32);
    push_u32(&mut raw, seq_text.encode_utf16().count() as u32);
    raw.extend_from_slice(seq_text.as_bytes());

    push_u32(&mut raw, conc_text.len() as u32);
    push_u32(&mut raw, conc_text.chars().count() as u32);
    push_u32(&mut raw, conc_text.encode_utf16().count() as u32);
    raw.extend_from_slice(conc_text.as_bytes());

    fs::write(dir.join("trace.bin"), &raw).unwrap();
}

pub fn load(dir: &Path) -> Trace {
    let raw = fs::read(dir.join("trace.bin")).unwrap();
    assert_eq!(&raw[0..8], TRACE_HEAD);
    let mut at = 8usize;
    let seq_n = read_u32(&raw, &mut at) as usize;
    assert_eq!(seq_n, SEQ_OPS);
    let mut seq = Vec::with_capacity(seq_n);
    for _ in 0..seq_n {
        seq.push(read_op(&raw, &mut at));
    }
    let conc_n = read_u32(&raw, &mut at) as usize;
    assert_eq!(conc_n, CONCURRENT_RECORDS);
    let mut conc = Vec::with_capacity(conc_n);
    for _ in 0..conc_n {
        conc.push(read_op(&raw, &mut at));
    }
    let seq_bytes = read_u32(&raw, &mut at) as usize;
    let seq_scalars = read_u32(&raw, &mut at);
    let seq_utf16 = read_u32(&raw, &mut at);
    let seq_expected = raw[at..at + seq_bytes].to_vec();
    at += seq_bytes;

    let conc_bytes = read_u32(&raw, &mut at) as usize;
    let conc_scalars = read_u32(&raw, &mut at);
    let conc_utf16 = read_u32(&raw, &mut at);
    let conc_expected = raw[at..at + conc_bytes].to_vec();
    at += conc_bytes;
    assert_eq!(at, raw.len());

    Trace {
        seq,
        conc,
        seq_expected,
        seq_scalars,
        seq_utf16,
        conc_expected,
        conc_scalars,
        conc_utf16,
    }
}
