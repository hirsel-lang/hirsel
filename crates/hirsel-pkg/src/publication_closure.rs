use std::io::{self, Write};

pub(crate) const MAGIC: &[u8; 8] = b"HIRSCLOS";
pub(crate) const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Key {
    pub kind: u8,
    pub digest: [u8; 32],
}

impl Key {
    fn write(self, mut write: impl FnMut(&[u8])) {
        write(&[self.kind]);
        write(&self.digest);
    }
}

fn write_header(root: Key, count: usize, mut write: impl FnMut(&[u8])) {
    write(MAGIC);
    write(&[VERSION]);
    root.write(&mut write);
    write_number(count, write);
}

pub fn write_bundle_prefix(out: &mut impl Write, root: Key, count: usize) -> io::Result<()> {
    let mut prefix = Vec::with_capacity(52);
    write_header(root, count, |bytes| prefix.extend_from_slice(bytes));
    out.write_all(&prefix)
}

pub fn write_member_prefix(out: &mut impl Write, key: Key, len: usize) -> io::Result<()> {
    let mut prefix = Vec::with_capacity(43);
    key.write(|bytes| prefix.extend_from_slice(bytes));
    write_number(len, |bytes| prefix.extend_from_slice(bytes));
    out.write_all(&prefix)
}

pub(crate) fn write_number(number: usize, write: impl FnMut(&[u8])) {
    write_u64(number as u64, write);
}

pub(crate) fn write_u64(mut number: u64, mut write: impl FnMut(&[u8])) {
    while number >= 128 {
        write(&[(number as u8 & 127) | 128]);
        number >>= 7;
    }
    write(&[number as u8]);
}

pub(crate) fn read_number(
    start: usize,
    max: u64,
    mut byte: impl FnMut() -> Result<u8, String>,
) -> Result<u64, String> {
    let mut value = 0u64;
    for shift in (0..=63).step_by(7) {
        let byte = byte()?;
        if shift == 63 && byte > 1 {
            break;
        }
        value |= u64::from(byte & 127) << shift;
        if byte & 128 == 0 {
            if (shift != 0 && byte == 0) || value > max {
                break;
            }
            return Ok(value);
        }
    }
    Err(format!("bad number at byte {start}"))
}

pub struct ExactClosure<K, S = std::hash::RandomState>(std::collections::HashMap<K, bool, S>);

impl<K: Copy + Ord + std::hash::Hash, S: std::hash::BuildHasher + Default> ExactClosure<K, S> {
    pub fn new(keys: impl IntoIterator<Item = K>) -> Self {
        Self(keys.into_iter().map(|key| (key, false)).collect())
    }

    pub fn require(&mut self, key: K) -> Option<bool> {
        Some(!std::mem::replace(self.0.get_mut(&key)?, true))
    }

    pub fn extra(&self) -> Option<K> {
        // Only a refusal needs key order. Report the same first extra
        // regardless of traversal order or the table's hash seed.
        self.0
            .iter()
            .filter_map(|(&key, &reached)| (!reached).then_some(key))
            .min()
    }
}

#[test]
fn exact_closure_keeps_typed_membership_and_first_extra() {
    let body = (0, [3_u8; 32]);
    let annex = (1, body.1);
    let group = (2, [1; 32]);
    let mut closure = ExactClosure::<_>::new([group, annex, body, annex]);
    assert_eq!(closure.require((0, group.1)), None);
    assert_eq!(closure.require(body), Some(true));
    assert_eq!(closure.require(body), Some(false));
    assert_eq!(closure.extra(), Some(annex));
    assert_eq!(closure.require(annex), Some(true));
    assert_eq!(closure.extra(), Some(group));
    assert_eq!(closure.require(group), Some(true));
    assert_eq!(closure.extra(), None);
}
