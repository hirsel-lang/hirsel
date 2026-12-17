//! The generated small-class table: decoded and validated at compile time.
//! `compiler/hirsel-size-class/FORMAT.md` defines the encoding.
use super::{DIRECT_WORDS, KIB_PAYLOAD_SLOT, SLAB_BINS};
use crate::heap::MIN_PAGE_BYTES;
use hirsel_core_ids::sha256::const_sha256 as sha256;

pub const BYTES: &[u8] = include_bytes!("small_classes.bin");
pub const DIGEST: [u8; 32] = [
    0x0a, 0xcf, 0xf5, 0x6c, 0xdd, 0x25, 0xba, 0xf0, 0x5b, 0x6d, 0x49, 0x27, 0x97, 0x17, 0x0a, 0xab,
    0xa0, 0x86, 0x39, 0x17, 0x35, 0x27, 0x6f, 0xd8, 0x8c, 0xf6, 0xd0, 0xae, 0x41, 0xdd, 0x61, 0xa7,
];

const MAGIC: [u8; 4] = *b"HSZC";
const SCHEMA: u8 = 1;
const WORD: usize = 8;
const HEADER: usize = 11;
const ROWS: usize = DIRECT_WORDS + 1;
pub const LEN: usize = HEADER + 3 * ROWS + ROWS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Length,
    Header,
    Sentinel,
    Alignment,
    /// A row's stride is smaller than its total.
    Coverage,
    Representable,
    BinBound,
    /// Strides or bins decrease, or a bin does not step exactly when its stride does.
    Order,
    /// A row skips a smaller class that would hold it.
    Loose,
    /// The last row is not the exceptional slot or its bin does not adjoin the computed classes.
    Slot,
    BinView,
    Digest,
}

impl Fault {
    pub const fn name(self) -> &'static str {
        match self {
            Fault::Length => "small-class table length",
            Fault::Header => "small-class table header",
            Fault::Sentinel => "small-class table sentinel row",
            Fault::Alignment => "small-class stride alignment",
            Fault::Coverage => "small-class stride below its total",
            Fault::Representable => "small-class stride past a page",
            Fault::BinBound => "small-class bin past the slab bins",
            Fault::Order => "small-class row order",
            Fault::Loose => "small-class row skips a smaller class",
            Fault::Slot => "small-class exceptional slot",
            Fault::BinView => "small-class bin view",
            Fault::Digest => "small-class table digest",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Table {
    pub rows: [(u16, u8); ROWS],
    pub bins: [u8; ROWS],
}

const fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub const fn validate(bytes: &[u8], digest: &[u8; 32]) -> Result<Table, Fault> {
    if bytes.len() != LEN {
        return Err(Fault::Length);
    }
    if bytes[0] != MAGIC[0]
        || bytes[1] != MAGIC[1]
        || bytes[2] != MAGIC[2]
        || bytes[3] != MAGIC[3]
        || bytes[4] != SCHEMA
        || bytes[5] as usize != WORD
        || bytes[6] as usize != WORD
        || le16(bytes, 7) as usize != DIRECT_WORDS
        || le16(bytes, 9) as usize != KIB_PAYLOAD_SLOT
    {
        return Err(Fault::Header);
    }
    let mut table = Table {
        rows: [(0, 0); ROWS],
        bins: [0; ROWS],
    };
    if le16(bytes, HEADER) != 0 || bytes[HEADER + 2] != 0 {
        return Err(Fault::Sentinel);
    }
    let mut words = 1;
    while words < ROWS {
        let at = HEADER + 3 * words;
        let stride = le16(bytes, at);
        let bin = bytes[at + 2];
        let s = stride as usize;
        let (prev, prev_bin) = table.rows[words - 1];
        let total = words * WORD;
        if !s.is_multiple_of(WORD) {
            return Err(Fault::Alignment);
        }
        if s < total {
            return Err(Fault::Coverage);
        }
        if s > MIN_PAGE_BYTES {
            return Err(Fault::Representable);
        }
        if bin as usize >= SLAB_BINS {
            return Err(Fault::BinBound);
        }
        let stepped = stride != prev;
        let next_bin = if words == 1 { 0 } else { prev_bin as usize + 1 };
        if stride < prev || (stepped && bin as usize != next_bin) || (!stepped && bin != prev_bin) {
            return Err(Fault::Order);
        }
        if stepped && prev as usize >= total {
            return Err(Fault::Loose);
        }
        table.rows[words] = (stride, bin);
        words += 1;
    }
    let (last, last_bin) = table.rows[DIRECT_WORDS];
    let adjoins = last_bin as usize + 1 == super::computed(KIB_PAYLOAD_SLOT + 1).1 as usize;
    if last as usize != KIB_PAYLOAD_SLOT || !adjoins {
        return Err(Fault::Slot);
    }
    let view = HEADER + 3 * ROWS;
    let mut i = 0;
    while i < ROWS {
        if bytes[view + i] != table.rows[i].1 {
            return Err(Fault::BinView);
        }
        table.bins[i] = bytes[view + i];
        i += 1;
    }
    let found = sha256(bytes);
    let mut i = 0;
    while i < 32 {
        if found[i] != digest[i] {
            return Err(Fault::Digest);
        }
        i += 1;
    }
    Ok(table)
}

#[cfg(test)]
mod tests;
