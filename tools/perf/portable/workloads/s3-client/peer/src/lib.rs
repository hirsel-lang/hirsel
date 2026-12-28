pub mod native;
pub mod run;
pub mod sdk;

use bytes::Bytes;

pub const REGION: &str = "us-east-1";
pub const BUCKET: &str = "bench";
pub const ACCESS_KEY: &str = "LOOPBACKEXAMPLE00000";
pub const SECRET_KEY: &str = "loopback-example-secret-key-for-benching";
pub const PART: usize = 5 << 20;
pub const SPAN: usize = 64 << 10;

/// Where a client connects. `ca` is a PEM file of extra roots.
pub struct Target {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    pub ca: Option<Vec<u8>>,
}

/// Every object of `size` bytes is a window of this buffer.
pub fn pattern(size: usize) -> Bytes {
    let mut x = size as u64;
    let bytes: Vec<u8> = (0..size + 4096)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 56) as u8
        })
        .collect();
    Bytes::from(bytes)
}

pub fn window(size: usize, i: usize) -> std::ops::Range<usize> {
    let from = i % 64 * 61;
    from..from + size
}
