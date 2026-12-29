use super::*;
use jsonwebtoken::jwk::{Jwk, JwkSet};
use p256::pkcs8::EncodePrivateKey;
use std::io::BufWriter;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn claims(&mut self, i: usize) -> Claims {
        let v = self.next();
        let mut aud = vec!["bench".to_string()];
        for _ in 0..v % 4 {
            aud.push(format!("service-{}", self.next() % 64));
        }
        let scopes = (0..1 + self.next() % 6)
            .map(|_| format!("scope-{}", self.next() % 256))
            .collect();
        Claims {
            iss: format!("issuer-{}", v % 3),
            sub: format!("fixture-{}", self.next()),
            aud,
            exp: Some(if i % 17 == 0 {
                NOW - LEEWAY + 1
            } else {
                NOW + 100 + v % 3600
            }),
            nbf: if i % 19 == 0 {
                NOW + LEEWAY
            } else {
                NOW - v % 300
            },
            iat: NOW - 3600 - v % 100,
            jti: format!("batch-{i}-{:016x}", self.next()),
            scopes,
        }
    }
}

fn keys(rng: &mut SplitMix64) -> Vec<EncodingKey> {
    let mut keys = Vec::new();
    let mut signing = BufWriter::new(File::create("signing.txt").unwrap());
    let mut jwks = Vec::new();
    for i in 0..32 {
        let mut seed = [0; 32];
        for chunk in seed.chunks_exact_mut(8) {
            chunk.copy_from_slice(&rng.next().to_le_bytes());
        }
        let (key, material) = match algorithm(i) {
            HS256 => (EncodingKey::from_secret(&seed).unwrap(), seed.to_vec()),
            EdDSA => {
                let key = ed25519_dalek::pkcs8::KeypairBytes {
                    secret_key: seed,
                    public_key: None,
                };
                let der = key.to_pkcs8_der().unwrap();
                (
                    EncodingKey::from_ed_der(der.as_bytes()),
                    der.as_bytes().to_vec(),
                )
            }
            ES256 => {
                let key = p256::SecretKey::from_slice(&seed).unwrap();
                let der = key.to_pkcs8_der().unwrap();
                (
                    EncodingKey::from_ec_der(der.as_bytes()),
                    der.as_bytes().to_vec(),
                )
            }
            _ => unreachable!(),
        };
        writeln!(signing, "{}", B64.encode(material)).unwrap();
        let mut jwk = Jwk::from_encoding_key(&key, algorithm(i)).unwrap();
        jwk.common.key_id = Some(kid(i));
        jwks.push(jwk);
        keys.push(key);
    }
    for (name, subset) in [("keys", &jwks[..]), ("public", &jwks[12..])] {
        let set = JwkSet {
            keys: subset.to_vec(),
        };
        fs::write(format!("{name}.json"), serde_json::to_vec(&set).unwrap()).unwrap();
    }
    keys
}

fn control(i: usize, mut h: Header, mut c: Claims, k: &EncodingKey) -> (&'static str, String) {
    let sign = |h: &Header, c: &Claims| encode(h, c, k).unwrap();
    let t = sign(&h, &c);
    let mut parts: Vec<_> = t.split('.').map(str::to_owned).collect();
    let class = match i % 10 {
        0 => {
            parts[0] = B64.encode(r#"{"typ":"JWT","alg":"none","kid":"fixture-0"}"#);
            parts[2].clear();
            "algorithm"
        }
        1 => {
            h.alg = if h.alg == HS256 { EdDSA } else { HS256 };
            parts[0] = B64.encode(serde_json::to_vec(&h).unwrap());
            "algorithm"
        }
        2 => {
            c.sub.push_str("-changed");
            parts[1] = B64.encode(serde_json::to_vec(&c).unwrap());
            "signature"
        }
        3 => {
            let mut sig = B64.decode(&parts[2]).unwrap();
            sig[0] ^= 1;
            parts[2] = B64.encode(sig);
            "signature"
        }
        4 => {
            c.exp = Some(NOW - LEEWAY - 1);
            return ("expired", sign(&h, &c));
        }
        5 => {
            c.nbf = NOW + LEEWAY + 1;
            return ("future", sign(&h, &c));
        }
        6 => {
            c.exp = None;
            return ("missing-exp", sign(&h, &c));
        }
        7 => {
            h.kid = Some("absent".into());
            return ("kid", sign(&h, &c));
        }
        8 => {
            parts[0].replace_range(..1, "!");
            "encoding"
        }
        _ => {
            parts.pop();
            "segments"
        }
    };
    (class, parts.join("."))
}

pub fn generate() {
    let mut rng = SplitMix64(0x4a575439);
    let keys = keys(&mut rng);
    let mut valid = BufWriter::new(File::create("valid.tsv").unwrap());
    let mut negative = BufWriter::new(File::create("negative.tsv").unwrap());
    for i in 0..4096 {
        let id = i % 32;
        let h = header(id);
        let c = rng.claims(i);
        let token = encode(&h, &c, &keys[id]).unwrap();
        writeln!(valid, "{id}\tok\t{token}").unwrap();
    }
    for i in 0..1024 {
        let id = if i % 10 == 1 {
            [0, 12][i / 10 % 2]
        } else {
            (rng.next() % 32) as usize
        };
        let (class, token) = control(i, header(id), rng.claims(i + 4096), &keys[id]);
        writeln!(negative, "{id}\t{class}\t{token}").unwrap();
    }
}
