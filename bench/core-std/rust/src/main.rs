//! SOTA Rust twin of the Hirsel core-std driver (bench/core-std/hirsel).
//!
//! usage: core-std-sota <case> <iters> <gate> [dump]
//!        core-std-sota zstd-frame <in> <out>     (writes the libzstd L3 corpus frame)
//!        core-std-sota unzstd <in> <out>         (decodes a frame with libzstd)
//!
//! Run from the kit directory: corpus files and the gate are relative paths. Each case
//! prints READY, reads one gate byte, runs its timed loop, prints `DONE <ns>`, reads one
//! more byte and ends with `RESULT <iters> <bytes> <checksum> <extra>`. With `dump`, a
//! case whose output bytes differ by design between arms prints `DUMP <hex>` first.

use std::io::{Read, Write};
use std::time::Instant;

mod benchzstd;
mod bytes_codec;
mod collections;
mod compress;
mod crc;
mod crc32c;
mod hash_crypto;
mod text_parse;

pub const FOLD_INIT: u64 = 0xCBF29CE484222325;

#[inline(always)]
pub fn fold(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x100000001B3);
}

pub fn mix64(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E3779B97F4A7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
    x ^ (x >> 31)
}

pub fn le64(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}

pub fn read(name: &str) -> Vec<u8> {
    std::fs::read(name).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn read_text(name: &str) -> String {
    String::from_utf8(read(name)).unwrap()
}

/// Non-empty lines of a corpus file.
pub fn lines(name: &str) -> Vec<String> {
    read_text(name)
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

pub struct Gate(std::fs::File);

impl Gate {
    fn wait(&mut self) {
        let mut b = [0u8];
        self.0.read_exact(&mut b).expect("gate closed");
    }

    pub fn start(&mut self) -> Instant {
        let mut out = std::io::stdout().lock();
        out.write_all(b"READY\n").unwrap();
        out.flush().unwrap();
        drop(out);
        self.wait();
        Instant::now()
    }

    pub fn stop(&mut self, t0: Instant) {
        let ns = t0.elapsed().as_nanos() as u64;
        let mut out = std::io::stdout().lock();
        writeln!(out, "DONE {ns}").unwrap();
        out.flush().unwrap();
        drop(out);
        self.wait();
    }
}

#[derive(Default)]
pub struct Outcome {
    pub bytes: u64,
    pub checksum: u64,
    pub extra: u64,
    pub dump: Vec<u8>,
}

type Case = fn(u64, &mut Gate) -> Outcome;

const CASES: &[(&str, Case)] = &[
    ("zstd-bench-encode", benchzstd::encode),
    ("zstd-bench-decode", benchzstd::decode),
    ("zstd-decode", compress::zstd_decode),
    ("zstd-encode-l3", compress::zstd_encode),
    ("gzip-inflate", compress::gzip_inflate),
    ("gzip-deflate-l6", compress::gzip_deflate),
    ("crc32", hash_crypto::crc32),
    ("crc32c", hash_crypto::crc32c),
    ("crc64nvme", hash_crypto::crc64nvme),
    ("xxh3", hash_crypto::xxh3),
    ("sha256", hash_crypto::sha256),
    ("sha512", hash_crypto::sha512),
    ("sha3-256", hash_crypto::sha3_256),
    ("hmac-sha256", hash_crypto::hmac_sha256),
    ("argon2id", hash_crypto::argon2id),
    ("aes256gcm-seal", hash_crypto::aes256gcm_seal),
    ("ed25519-verify", hash_crypto::ed25519_verify),
    ("x25519-agree", hash_crypto::x25519_agree),
    ("mlkem768", hash_crypto::mlkem768),
    ("mldsa65-verify", hash_crypto::mldsa65_verify),
    ("rsa2048-pss-verify", hash_crypto::rsa2048_pss_verify),
    ("p256-verify", hash_crypto::p256_verify),
    ("find-byte", bytes_codec::find_byte),
    ("utf8-validate", bytes_codec::utf8_validate),
    ("base64", bytes_codec::base64),
    ("hex", bytes_codec::hex),
    ("json-parse", text_parse::json_parse),
    ("json-cursor", text_parse::json_cursor),
    ("json-writer", text_parse::json_writer),
    ("json-skip", text_parse::json_skip),
    ("http1-request", text_parse::http1_request),
    ("http1-response", text_parse::http1_response),
    ("equal-ascii", text_parse::equal_ascii),
    ("ws-mask", text_parse::ws_mask),
    ("uri-parse", text_parse::uri_parse),
    ("string-find", text_parse::string_find),
    ("nfc", text_parse::nfc),
    ("case-fold", text_parse::case_fold),
    ("int", text_parse::int),
    ("float-parse", text_parse::float_parse),
    ("float-format", text_parse::float_format),
    ("sort-u64", collections::sort_u64),
    ("sort-stable", collections::sort_stable),
    ("map", collections::map),
    ("set", collections::set),
    ("omap", collections::omap),
    ("codec", collections::codec),
    ("key32-eq", collections::key32_eq),
    ("key32-build", collections::key32_build),
    ("key32-fold", collections::key32_fold),
    ("key32-hit-64", collections::key32_hit_64),
    ("key32-hit-64k", collections::key32_hit_64k),
    ("key32-hit-64k-seq", collections::key32_hit_64k_seq),
    ("key32-hit-64k-rand", collections::key32_hit_64k_rand),
    ("key32-miss-64k", collections::key32_miss),
    ("key32-repeat", collections::key32_repeat),
    ("key32-singleton", collections::key32_singleton),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "zstd-frame" => {
            let data = read(&args[1]);
            let mut out = Vec::with_capacity(zstd_safe::compress_bound(data.len()));
            zstd_safe::compress(&mut out, &data, 3).unwrap();
            std::fs::write(&args[2], out).unwrap();
            return;
        }
        "unzstd" => {
            let frame = read(&args[1]);
            let mut out = Vec::with_capacity(1 << 24);
            zstd_safe::decompress(&mut out, &frame).unwrap();
            std::fs::write(&args[2], out).unwrap();
            return;
        }
        _ => {}
    }
    let case = CASES
        .iter()
        .find(|(name, _)| *name == args[0])
        .unwrap_or_else(|| panic!("unknown case {}", args[0]));
    let iters: u64 = args[1].parse().unwrap();
    assert!(iters > 0, "iters must be at least 1");
    let mut gate = Gate(std::fs::File::open(&args[2]).unwrap());
    let o = (case.1)(iters, &mut gate);
    let mut out = std::io::stdout().lock();
    if args.get(3).is_some_and(|m| m == "dump") && !o.dump.is_empty() {
        out.write_all(b"DUMP ").unwrap();
        out.write_all(base16ct::lower::encode_string(&o.dump).as_bytes())
            .unwrap();
        out.write_all(b"\n").unwrap();
    }
    writeln!(out, "RESULT {iters} {} {} {}", o.bytes, o.checksum, o.extra).unwrap();
}
