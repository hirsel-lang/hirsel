mod corpus;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use jsonwebtoken::{
    Algorithm::{self, ES256, EdDSA, HS256},
    DecodingKey, EncodingKey, Header, Validation, decode, decode_header, encode,
    errors::{Error, ErrorKind},
    jwk::JwkSet,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const NOW: u64 = 1_800_000_000;
const LEEWAY: u64 = 30;

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanos: i64,
}
unsafe extern "C" {
    fn __real_clock_gettime(id: i32, ts: *mut Timespec) -> i32;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap_clock_gettime(id: i32, ts: *mut Timespec) -> i32 {
    if id == 0 {
        unsafe {
            ts.write(Timespec {
                seconds: NOW as i64,
                nanos: 0,
            });
        }
        0
    } else {
        unsafe { __real_clock_gettime(id, ts) }
    }
}

#[derive(Deserialize, Serialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Claims {
    iss: String,
    sub: String,
    aud: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exp: Option<u64>,
    nbf: u64,
    iat: u64,
    jti: String,
    scopes: Vec<String>,
}

fn algorithm(i: usize) -> Algorithm {
    match i {
        0..12 => HS256,
        12..22 => EdDSA,
        22..32 => ES256,
        _ => panic!("key index"),
    }
}
fn kid(i: usize) -> String {
    format!("fixture-{i}")
}
fn header(i: usize) -> Header {
    let mut h = Header::new(algorithm(i));
    h.kid = Some(kid(i));
    h
}
fn validation(alg: Algorithm) -> Validation {
    let mut v = Validation::new(alg);
    v.validate_nbf = true;
    v.leeway = LEEWAY;
    v.set_issuer(&["issuer-0", "issuer-1", "issuer-2"]);
    v.set_audience(&["bench"]);
    v.set_required_spec_claims(&["exp", "iss", "aud"]);
    v
}

type Keys = HashMap<String, (DecodingKey, Validation)>;
fn keys(root: &Path) -> Keys {
    let set: JwkSet = serde_json::from_slice(&fs::read(root.join("keys.json")).unwrap()).unwrap();
    let mut keys = Keys::new();
    for (i, k) in set.keys.iter().enumerate() {
        let id = k.common.key_id.clone().unwrap();
        assert_eq!(id, kid(i));
        assert_eq!(k.common.key_algorithm, Some(algorithm(i).into()));
        keys.insert(
            id,
            (DecodingKey::from_jwk(k).unwrap(), validation(algorithm(i))),
        );
    }
    assert_eq!(keys.len(), 32);
    keys
}
fn signing(root: &Path) -> Vec<(Header, EncodingKey)> {
    fs::read_to_string(root.join("signing.txt"))
        .unwrap()
        .lines()
        .enumerate()
        .map(|(i, s)| {
            let b = B64.decode(s).unwrap();
            let k = match algorithm(i) {
                HS256 => EncodingKey::from_secret(&b).unwrap(),
                EdDSA => EncodingKey::from_ed_der(&b),
                ES256 => EncodingKey::from_ec_der(&b),
                _ => unreachable!(),
            };
            (header(i), k)
        })
        .collect()
}

fn class(e: Error) -> &'static str {
    match e.kind() {
        ErrorKind::InvalidToken => "segments",
        ErrorKind::InvalidSignature => "signature",
        ErrorKind::InvalidAlgorithm => "algorithm",
        ErrorKind::Json(detail) if detail.to_string().contains("unknown variant `none`") => {
            "algorithm"
        }
        ErrorKind::Base64(_) => "encoding",
        ErrorKind::ExpiredSignature => "expired",
        ErrorKind::ImmatureSignature => "future",
        ErrorKind::MissingRequiredClaim(c) if c == "exp" => "missing-exp",
        _ => panic!("unexpected error {e}"),
    }
}

fn verify(t: &str, keys: &Keys) -> Result<Claims, &'static str> {
    let h = decode_header(t).map_err(class)?;
    let (key, rules) = keys.get(h.kid.as_ref().unwrap()).ok_or("kid")?;
    let data = decode::<Claims>(t, key, rules).map_err(class)?;
    Ok(data.claims)
}

fn payload(t: &str) -> Claims {
    serde_json::from_slice(&B64.decode(t.split('.').nth(1).unwrap()).unwrap()).unwrap()
}

fn oracle(t: &str, expected: &str, keys: &Keys) {
    let result = verify(t, keys);
    let status = result.as_ref().err().copied().unwrap_or("ok");
    assert_eq!(status, expected);
    let h = match decode_header(t) {
        Ok(h) => h,
        Err(e) => {
            assert_eq!(class(e), status);
            println!("-\t{status}\tskip\t-");
            return;
        }
    };
    let id = h.kid.as_ref().unwrap();
    assert_eq!(h.typ.as_deref(), Some("JWT"));
    assert!(h.cty.is_none());
    let prefix = format!("{:?}/{id}/JWT/-\t{status}", h.alg);
    let Some((k, v)) = keys.get(id) else {
        assert_eq!(status, "kid");
        println!("{prefix}\tskip\t-");
        return;
    };
    if v.algorithms != [h.alg] {
        assert_eq!(status, "algorithm");
        println!("{prefix}\tskip\t-");
        return;
    }
    let (message, sig) = t.rsplit_once('.').unwrap();
    let verified = jsonwebtoken::crypto::verify(sig, message.as_bytes(), k, h.alg).unwrap();
    assert_eq!(verified, status != "signature");
    if !verified {
        println!("{prefix}\tbad\t-");
        return;
    }
    let parsed = payload(t);
    if let Ok(ref c) = result {
        assert_eq!(c, &parsed);
        assert_eq!(decode::<Claims>(t, k, v).unwrap().header, h);
    }
    println!(
        "{prefix}\tgood\t{}",
        serde_json::to_string(&parsed).unwrap()
    );
}

fn toggle(args: &[String], command: &[u8]) {
    if args.is_empty() {
        return;
    }
    assert_eq!(args[0], "--perf-fifo");
    if !Path::new(&args[1]).exists() && !Path::new(&args[2]).exists() {
        return;
    }
    File::options()
        .write(true)
        .open(&args[1])
        .unwrap()
        .write_all(command)
        .unwrap();
    let mut ack = [0; 5];
    File::open(&args[2]).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn main() {
    assert_eq!(jsonwebtoken::get_current_timestamp(), NOW);
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = args[0].as_str();
    if mode == "generate" {
        return corpus::generate();
    }
    let root = Path::new(args.get(1).map_or(".", String::as_str));
    let keys = keys(root);
    let valid = fs::read_to_string(root.join("valid.tsv")).unwrap();
    let negative = fs::read_to_string(root.join("negative.tsv")).unwrap();
    assert_eq!(valid.lines().count(), 4096);
    assert_eq!(negative.lines().count(), 1024);
    let rows = valid.lines().chain(negative.lines()).map(|line| {
        let (id, rest) = line.split_once('\t').unwrap();
        let (class, token) = rest.split_once('\t').unwrap();
        (id.parse::<usize>().unwrap(), class, token)
    });
    if mode == "boundary" {
        let mut c = payload(rows.take(1).next().unwrap().2);
        let (h, k) = &signing(root)[0];
        c.exp = Some(NOW - LEEWAY);
        let t = encode(h, &c, k).unwrap();
        assert_eq!(verify(&t, &keys).unwrap(), c);
        println!("Keats accepts exp == now - leeway");
        return;
    }
    if mode == "oracle" {
        for (_, expected, t) in rows {
            oracle(t, expected, &keys);
        }
        return;
    }
    if mode == "cross" {
        let signed = fs::read_to_string(root.join("signed.txt")).unwrap();
        assert_eq!(signed.lines().count(), 4096);
        for ((i, _, original), t) in rows.take(4096).zip(signed.lines()) {
            assert_eq!(decode_header(t).unwrap(), header(i));
            assert_eq!(verify(t, &keys).unwrap(), payload(original));
        }
        return;
    }
    let (alg, passes) = match mode {
        "hs256" | "sign-hs256" => (HS256, 8),
        "eddsa" | "sign-eddsa" => (EdDSA, 1),
        "es256" | "sign-es256" => (ES256, 1),
        "reject" => (HS256, 2),
        _ => panic!("unknown row"),
    };
    let sign = mode.starts_with("sign-");
    let reject = mode == "reject";
    let inputs: Vec<_> = rows
        .filter(|&(i, status, _)| {
            if reject {
                status != "ok"
            } else {
                status == "ok" && algorithm(i) == alg
            }
        })
        .map(|(i, _, t)| (i, t, sign.then(|| payload(t))))
        .collect();
    let signing = signing(root);
    let mut sum = 0u64;
    toggle(&args[2..], b"enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        for (i, t, c) in &inputs {
            sum += if let Some(claims) = c {
                let (h, k) = &signing[*i];
                std::hint::black_box(encode(h, claims, k).unwrap()).len() as u64
            } else if reject {
                verify(t, &keys).unwrap_err().len() as u64
            } else {
                let c = verify(t, &keys).unwrap();
                c.exp.unwrap() + c.iat + c.nbf + (c.aud.len() + c.sub.len() + c.jti.len()) as u64
            };
        }
    }
    let ns = start.elapsed().as_nanos();
    toggle(&args[2..], b"disable\n");
    let n = passes * inputs.len();
    println!(r#"{{"kernel_ns":{ns},"tokens":{n},"checksum":{sum}}}"#);
}
