use hirsel_core_ids::ContentHash;
use ring::{aead, hkdf, rand};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"HTSEAL1\0";
const CHUNK: usize = 64 * 1024;
const TAG: usize = 16;

fn key(salt: &[u8], binding: &[u8]) -> io::Result<aead::LessSafeKey> {
    let path = std::env::var_os("HIRSEL_TAPE_KEY_FILE").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "set HIRSEL_TAPE_KEY_FILE to a 32-byte key file",
        )
    })?;
    let mut file = File::open(path)?;
    let mut bytes = [0; 32];
    file.read_exact(&mut bytes)?;
    if file.read(&mut [0])? != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a 32-byte tape key",
        ));
    }
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&bytes);
    let info = [MAGIC.as_slice(), binding];
    let okm = prk
        .expand(&info, &aead::CHACHA20_POLY1305)
        .expect("HKDF key size");
    Ok(aead::LessSafeKey::new(aead::UnboundKey::from(okm)))
}

pub(crate) fn check_key() -> io::Result<()> {
    key(&[0; 32], &[]).map(drop)
}

fn nonce(index: u64) -> aead::Nonce {
    let mut bytes = [0; 12];
    bytes[4..].copy_from_slice(&index.to_be_bytes());
    aead::Nonce::assume_unique_for_key(bytes)
}

pub fn seal(mut source: impl Read, destination: &Path, pin: Option<ContentHash>) -> io::Result<()> {
    let mut binding = vec![u8::from(pin.is_some())];
    if let Some(pin) = pin {
        binding.extend(pin.0);
    }
    let salt = rand::generate::<[u8; 32]>(&rand::SystemRandom::new())
        .map_err(|_| io::Error::other("tape salt unavailable"))?
        .expose();
    let key = key(&salt, &binding)?;
    super::write_staged_noclobber(destination, |output| {
        output.write_all(MAGIC)?;
        output.write_all(&salt)?;
        output.write_all(&binding)?;
        let mut chunk = Vec::with_capacity(CHUNK + TAG);
        for index in 0..=u64::MAX {
            chunk.clear();
            (&mut source).take(CHUNK as u64).read_to_end(&mut chunk)?;
            let end = chunk.len() < CHUNK;
            key.seal_in_place_append_tag(
                nonce(index),
                aead::Aad::from([u8::from(end)]),
                &mut chunk,
            )
            .map_err(|_| io::Error::other("tape encryption failed"))?;
            output.write_all(&chunk)?;
            if end {
                return Ok(());
            }
        }
        Err(io::Error::other("sealed tape nonce space exhausted"))
    })
}
