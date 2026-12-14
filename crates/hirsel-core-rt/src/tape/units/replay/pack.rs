//! Unpacking recorded wire `Value` bytes into packed crossing buffers.
use super::super::super::*;
use hirsel_core_layout::cross::{ELEMENT, PADDING, SEQ, elements, live, sequences};

pub(in crate::tape) enum Unpacked {
    /// The value does not have the receiving type's layout.
    Layout,
    MissingCode,
    Unsupported(&'static str),
    Fault(Fault),
}

impl Unpacked {
    pub(in crate::tape) fn observed(self, layout: &str) -> &str {
        match self {
            Self::MissingCode => "a function descriptor the replaying build does not have",
            _ => layout,
        }
    }
}

impl From<format::Corrupt> for Unpacked {
    fn from(_: format::Corrupt) -> Self {
        Unpacked::Layout
    }
}

/// A value's wire form (`helper::value`) packed into `flat` as a crossing
/// packs it: its `len` plain bytes at `at`, each owner row of `owners` (offsets in
/// `flat`) filled, then each list's elements in owner-row order. A list's
/// length is written in its row; every other owner word is what `word` reads
/// from its part, given the row's kind.
pub(in crate::tape) fn packed(
    value: &[u8],
    flat: Vec<u8>,
    span: (usize, usize),
    owners: &[[u64; 4]],
    word: &mut dyn FnMut(u64, &mut format::Cursor<'_>) -> Result<u64, Unpacked>,
) -> Result<Vec<u8>, Unpacked> {
    let mut c = format::Cursor::new(value);
    let plain = c.bytes()?;
    let parts = c.varint()?;
    let out = packed_body(plain, parts, &mut c, flat, span, owners, word)?;
    if !c.done() {
        return Err(Unpacked::Layout);
    }
    Ok(out)
}

/// Unpack a value whose `plain` bytes and `parts` count have already been read
/// from `c`, leaving `c` positioned immediately after this value's last part.
pub(in crate::tape) fn packed_body(
    plain: &[u8],
    parts: u64,
    c: &mut format::Cursor<'_>,
    mut flat: Vec<u8>,
    (at, len): (usize, usize),
    owners: &[[u64; 4]],
    word: &mut dyn FnMut(u64, &mut format::Cursor<'_>) -> Result<u64, Unpacked>,
) -> Result<Vec<u8>, Unpacked> {
    if owners
        .iter()
        .any(|o| o[1] == hirsel_core_layout::cross::RESOURCE)
    {
        return Err(Unpacked::Unsupported("a resource crossing"));
    }
    if plain.len() != len {
        return Err(Unpacked::Layout);
    }
    flat.get_mut(at..at + len)
        .ok_or(Unpacked::Layout)?
        .copy_from_slice(plain);
    let rows = live(owners, &|at, width| {
        let mut word = [0u8; 8];
        let at = at as usize;
        if let Some(tag) = flat.get(at..at + width as usize) {
            word[..tag.len()].copy_from_slice(tag);
        }
        u64::from_le_bytes(word)
    });
    let mut held = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let inner = elements(&rows[i + 1..]);
        if rows[i][1] != PADDING {
            held.push((rows[i], inner));
        }
        i += 1 + inner.len();
    }
    held.sort_by_key(|o| o.0[0]);
    let mut remaining = parts;
    let mut lists = BTreeMap::new();
    for ([at, kind, element, _], inner) in held {
        remaining = remaining.checked_sub(1).ok_or(Unpacked::Layout)?;
        if kind != SEQ {
            let w = word(kind, c)?;
            let at = at as usize;
            flat.get_mut(at..at + 8)
                .ok_or(Unpacked::Layout)?
                .copy_from_slice(&w.to_le_bytes());
            continue;
        }
        if c.u8() != Ok(0) {
            return Err(Unpacked::Layout);
        }
        let raw_elements = c.bytes().map_err(|_| Unpacked::Layout)?;
        let len = (raw_elements.len() as u64)
            .checked_div(element)
            .filter(|len| len * element == raw_elements.len() as u64)
            .ok_or(Unpacked::Layout)?;
        let at = at as usize;
        flat.get_mut(at + 8..at + 16)
            .ok_or(Unpacked::Layout)?
            .copy_from_slice(&len.to_le_bytes());
        let mut elements = raw_elements.to_vec();
        if len > 0 && !inner.is_empty() {
            let stripped: Vec<_> = inner
                .iter()
                .map(|&[offset, kind, low, count]| [offset, kind & !ELEMENT, low, count])
                .collect();
            let stride = element as usize;
            for e in 0..len as usize {
                let base = e * stride;
                let mut words = live(&stripped, &|at, width| {
                    let at = base + at as usize;
                    let mut word = [0u8; 8];
                    if let Some(tag) = elements.get(at..at + width as usize) {
                        word[..tag.len()].copy_from_slice(tag);
                    }
                    u64::from_le_bytes(word)
                });
                words.sort_by_key(|o| o[0]);
                for [offset, kind, ..] in words {
                    if kind == PADDING {
                        continue;
                    }
                    remaining = remaining.checked_sub(1).ok_or(Unpacked::Layout)?;
                    let w = word(kind, c)?;
                    let slot = base + offset as usize;
                    elements
                        .get_mut(slot..slot + 8)
                        .ok_or(Unpacked::Layout)?
                        .copy_from_slice(&w.to_le_bytes());
                }
            }
        }
        lists.insert(at as u64, elements);
    }
    if remaining != 0 {
        return Err(Unpacked::Layout);
    }
    for (row, _) in sequences(&rows) {
        if let Some(elements) = lists.get(&row[0]) {
            flat.extend_from_slice(elements);
        }
    }
    Ok(flat)
}
