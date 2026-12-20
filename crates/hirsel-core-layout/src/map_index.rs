use crate::map_hash::PreparedKey;

pub const MAX_CAPACITY: u64 = 1 << 59;
pub const WIDE_CAPACITY: u64 = 1 << 32;
pub const GROUP_WIDTH: usize = 16;
pub const HEADER_BYTES: u64 = 32;
pub const NARROW_GROUP_BYTES: u64 = 80;
pub const WIDE_GROUP_BYTES: u64 = 144;

const MIX: u64 = 0x9e3779b97f4a7c15;

pub fn derive(key: &[u8; 16]) -> (u64, u64, [u8; 16]) {
    let key = PreparedKey::new(key);
    let mut strong = [0; 16];
    strong[..8].copy_from_slice(&key.raw(b"hirsel.map.strong.0").to_le_bytes());
    strong[8..].copy_from_slice(&key.raw(b"hirsel.map.strong.1").to_le_bytes());
    (
        key.raw(b"hirsel.map.fast.0"),
        key.raw(b"hirsel.map.fast.1"),
        strong,
    )
}

#[inline]
fn fold(a: u64, b: u64) -> u64 {
    let product = u128::from(a) * u128::from(b);
    product as u64 ^ (product >> 64) as u64
}

#[inline]
pub fn fast_word(word: u64, s0: u64) -> u64 {
    fold(word ^ s0, MIX)
}

#[inline]
pub fn fast_bytes(bytes: &[u8], s0: u64, s1: u64) -> u64 {
    let mut remaining = bytes;
    let mut z = s0;
    while remaining.len() > GROUP_WIDTH {
        let (group, rest) = remaining.split_first_chunk::<GROUP_WIDTH>().unwrap();
        let (low, high) = group.split_at(8);
        z = fold(
            z ^ u64::from_le_bytes(low.try_into().unwrap()),
            s1 ^ u64::from_le_bytes(high.try_into().unwrap()),
        );
        remaining = rest;
    }
    let (low, high) = remaining.split_at(remaining.len().min(8));
    let mut w0 = [0; 8];
    let mut w1 = [0; 8];
    w0[..low.len()].copy_from_slice(low);
    w1[..high.len()].copy_from_slice(high);
    let t = fold(
        z ^ u64::from_le_bytes(w0),
        (s1 ^ u64::from_le_bytes(w1)).wrapping_add(bytes.len() as u64),
    );
    fold(t, MIX)
}
