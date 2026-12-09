//! Checksums, hashes, KDF, AEAD, key agreement, KEM and signature verification.
//!
//! Hash loops feed byte 0 of each digest back into the input so no call can be hoisted.

use crate::{FOLD_INIT, Gate, Outcome, fold, le64, read};
use ring::{aead, agreement, digest, hmac, rand, signature};
use std::hint::black_box;

fn rehash(iters: u64, g: &mut Gate, name: &str, hash: impl Fn(&[u8]) -> u64) -> Outcome {
    let mut b = read(name);
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        let d = hash(&b);
        fold(&mut h, d);
        b[0] = d as u8;
    }
    g.stop(t);
    Outcome {
        bytes: iters * b.len() as u64,
        checksum: h,
        ..Default::default()
    }
}

pub fn crc32(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| crc32fast::hash(b) as u64)
}

pub fn crc32c(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| {
        crate::crc32c::crc32c(0, b) as u64
    })
}

pub fn crc64nvme(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| crate::crc::crc64nvme(0, b))
}

pub fn xxh3(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", twox_hash::XxHash3_64::oneshot)
}

pub fn sha256(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| {
        le64(digest::digest(&digest::SHA256, b).as_ref())
    })
}

pub fn sha512(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| {
        le64(digest::digest(&digest::SHA512, b).as_ref())
    })
}

pub fn sha3_256(iters: u64, g: &mut Gate) -> Outcome {
    rehash(iters, g, "random.bin", |b| le64(&libcrux_sha3::sha256(b)))
}

/// One-shot HMAC(key, message) per call, key schedule included, as std.hmac.sha256.
pub fn hmac_sha256(iters: u64, g: &mut Gate) -> Outcome {
    let key: Vec<u8> = (0..32).collect();
    let mut b = read("random.bin");
    b.truncate(4096);
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        let tag = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &key), &b);
        let d = tag.as_ref();
        fold(&mut h, le64(d));
        b[0] = d[0];
    }
    g.stop(t);
    Outcome {
        bytes: iters * b.len() as u64,
        checksum: h,
        ..Default::default()
    }
}

pub fn argon2id(iters: u64, g: &mut Gate) -> Outcome {
    use argon2::{Algorithm, Argon2, Params, Version};
    let a = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(4096, 3, 1, Some(32)).unwrap(),
    );
    let mut password: Vec<u8> = b"correct horse battery".to_vec();
    let salt: Vec<u8> = (100..116).collect();
    let mut out = [0u8; 32];
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        a.hash_password_into(&password, &salt, &mut out).unwrap();
        fold(&mut h, le64(&out));
        password[0] = out[0];
    }
    g.stop(t);
    Outcome {
        bytes: iters * 4096 * 1024,
        checksum: h,
        ..Default::default()
    }
}

pub fn aes256gcm_seal(iters: u64, g: &mut Gate) -> Outcome {
    let raw: Vec<u8> = (0..32).map(|i| i * 7 + 1).collect();
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &raw).unwrap());
    let aad: Vec<u8> = (0..16).collect();
    let mut plain = read("random.bin");
    plain.truncate(16384);
    let mut out = Vec::with_capacity(plain.len() + 16);
    let mut h = FOLD_INIT;
    let t = g.start();
    for i in 0..iters {
        let mut nonce = [0u8; 12];
        nonce[4..].copy_from_slice(&i.to_le_bytes());
        out.clear();
        out.extend_from_slice(&plain);
        key.seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(&aad),
            &mut out,
        )
        .unwrap();
        fold(&mut h, le64(&out[out.len() - 8..]));
    }
    g.stop(t);
    Outcome {
        bytes: iters * plain.len() as u64,
        checksum: h,
        ..Default::default()
    }
}

fn verify(iters: u64, g: &mut Gate, check: impl Fn() -> bool) -> Outcome {
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        fold(&mut h, black_box(check()) as u64);
    }
    g.stop(t);
    Outcome {
        bytes: iters,
        checksum: h,
        ..Default::default()
    }
}

pub fn ed25519_verify(iters: u64, g: &mut Gate) -> Outcome {
    let (key, msg, sig) = (read("ed25519.key"), read("msg.bin"), read("ed25519.sig"));
    let key = signature::UnparsedPublicKey::new(&signature::ED25519, key);
    verify(iters, g, || key.verify(black_box(&msg), &sig).is_ok())
}

pub fn p256_verify(iters: u64, g: &mut Gate) -> Outcome {
    let (key, msg, sig) = (read("p256.key"), read("msg.bin"), read("p256.sig"));
    let key = signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, key);
    verify(iters, g, || key.verify(black_box(&msg), &sig).is_ok())
}

pub fn rsa2048_pss_verify(iters: u64, g: &mut Gate) -> Outcome {
    let (n, e, msg, sig) = (
        read("rsa.n"),
        read("rsa.e"),
        read("msg.bin"),
        read("rsa.sig"),
    );
    let key = signature::RsaPublicKeyComponents { n, e };
    verify(iters, g, || {
        key.verify(&signature::RSA_PSS_2048_8192_SHA256, black_box(&msg), &sig)
            .is_ok()
    })
}

pub fn mldsa65_verify(iters: u64, g: &mut Gate) -> Outcome {
    use libcrux_ml_dsa::ml_dsa_65::{MLDSA65Signature, MLDSA65VerificationKey, verify as check};
    let (key, msg, sig) = (read("mldsa.key"), read("mldsa.msg"), read("mldsa.sig"));
    let key = MLDSA65VerificationKey::new(key.try_into().unwrap());
    let sig = MLDSA65Signature::new(sig.try_into().unwrap());
    verify(iters, g, || check(&key, black_box(&msg), b"", &sig).is_ok())
}

/// One fresh X25519 key share and one agreement with a fixed peer per iteration.
pub fn x25519_agree(iters: u64, g: &mut Gate) -> Outcome {
    let rng = rand::SystemRandom::new();
    let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, read("x25519.peer"));
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        let k = agreement::EphemeralPrivateKey::generate(&agreement::X25519, &rng).unwrap();
        let public = k.compute_public_key().unwrap();
        black_box(public.as_ref());
        let ok =
            agreement::agree_ephemeral(k, &peer, |s| black_box(s.len()) == 32).unwrap_or(false);
        fold(&mut h, ok as u64);
    }
    g.stop(t);
    Outcome {
        bytes: iters,
        checksum: h,
        ..Default::default()
    }
}

/// ML-KEM-768 KeyGen, Encaps and Decaps per iteration.
pub fn mlkem768(iters: u64, g: &mut Gate) -> Outcome {
    use aws_lc_rs::kem::{Ciphertext, DecapsulationKey, ML_KEM_768};
    let mut h = FOLD_INIT;
    let t = g.start();
    for _ in 0..iters {
        let dk = DecapsulationKey::generate(&ML_KEM_768).unwrap();
        let ek = dk.encapsulation_key().unwrap();
        let (ct, sent) = ek.encapsulate().unwrap();
        let got = dk.decapsulate(Ciphertext::from(ct.as_ref())).unwrap();
        fold(&mut h, (sent.as_ref() == got.as_ref()) as u64);
    }
    g.stop(t);
    Outcome {
        bytes: iters,
        checksum: h,
        ..Default::default()
    }
}
