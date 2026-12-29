use pki_types::{CertificateDer, ServerName, TrustAnchor, UnixTime};
use ring::digest::{Context, SHA256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use webpki::{anchor_from_trusted_cert, EndEntityCert, Error, KeyUsage};

type Der = CertificateDer<'static>;
struct Case<'a> {
    kind: &'a str,
    name: &'a str,
    ms: u64,
    chain: Vec<Der>,
}

fn certificate(hex: &str) -> Der {
    assert_eq!(hex.len() % 2, 0);
    Der::from(
        (0..hex.len())
            .step_by(2)
            .map(|p| u8::from_str_radix(&hex[p..p + 2], 16).unwrap())
            .collect::<Vec<_>>(),
    )
}

fn anchors(input: &[Der]) -> Vec<TrustAnchor<'_>> {
    input
        .iter()
        .map(|der| anchor_from_trusted_cert(der).unwrap())
        .collect()
}

fn verify(c: &Case, roots: &[TrustAnchor]) -> Result<(), Error> {
    let ee = EndEntityCert::try_from(&c.chain[0])?;
    ee.verify_for_usage(
        webpki::ALL_VERIFICATION_ALGS,
        roots,
        &c.chain[1..],
        UnixTime::since_unix_epoch(Duration::from_millis(c.ms)),
        KeyUsage::server_auth(),
        None,
        None,
    )?;
    ee.verify_is_valid_for_subject_name(&ServerName::try_from(c.name).unwrap())
}

fn verdict(result: Result<(), Error>) -> (u8, &'static str, &'static str) {
    match result {
        Ok(()) => (0, "accept", "accept"),
        Err(Error::CertExpired { .. }) => (1, "expired", "expired"),
        Err(Error::CertNotValidYet { .. }) => (2, "not-yet-valid", "future"),
        Err(Error::CertNotValidForName(_)) => (3, "name-mismatch", "mismatch"),
        Err(Error::UnknownIssuer) => (4, "unknown-issuer", "unknown"),
        Err(Error::InvalidSignatureForPublicKey) => (5, "invalid", "bad-signature"),
        Err(Error::EndEntityUsedAsCa) => (5, "invalid", "non-ca"),
        Err(Error::PathLenConstraintViolated) => (5, "invalid", "path-length"),
        Err(Error::NameConstraintViolation) => (5, "invalid", "excluded"),
        Err(Error::RequiredEkuNotFoundContext(_)) => (5, "invalid", "client-eku"),
        Err(Error::BadDer | Error::TrailingData(webpki::DerTypeId::SignedData)) => {
            (5, "invalid", "malformed")
        }
        Err(e) => panic!("unmapped webpki error {e:?}"),
    }
}

fn hash(parts: impl IntoIterator<Item = impl AsRef<[u8]>>) -> String {
    let mut sha = Context::new(&SHA256);
    for part in parts {
        sha.update(part.as_ref());
    }
    sha.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap()
        .write_all(command)
        .unwrap();
    let mut got = [0u8; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let row = args[0].as_str();
    let setup_start = Instant::now();
    let input = fs::read_to_string(
        std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("corpus.txt"),
    )
    .unwrap();
    let mut lines = input.lines();
    assert_eq!(lines.next(), Some("seed 0x58353039"));
    let trust: Vec<_> = lines
        .by_ref()
        .take(64)
        .map(|s| certificate(s.strip_prefix("anchor ").unwrap()))
        .collect();
    let cases: Vec<_> = lines
        .map(|s| {
            let mut f = s.split(' ');
            let kind = f.next().unwrap();
            let name = f.next().unwrap();
            let ms = f.next().unwrap().parse().unwrap();
            let _issuer_index: usize = f.next().unwrap().parse().unwrap();
            Case {
                kind,
                name,
                ms,
                chain: f.map(certificate).collect(),
            }
        })
        .collect();
    assert_eq!((trust.len(), cases.len()), (64, 128));
    let config = hash([input.as_bytes()]);
    let chain_der = hash(cases.iter().flat_map(|case| &case.chain));
    let trust_der = hash(&trust);
    let setup_ns = setup_start.elapsed().as_nanos();
    let roots = anchors(&trust);
    if row == "check" {
        let mut categories = Vec::new();
        for (i, c) in cases.iter().enumerate() {
            let (_, category, reason) = verdict(verify(c, &roots));
            let expected = match c.kind {
                "dns" | "ipv4" | "ipv6" | "permitted" | "deep" => "accept",
                "noncanonical" | "truncated" => "malformed",
                kind => kind,
            };
            assert_eq!(reason, expected, "case {i} {}", c.kind);
            assert_eq!(
                EndEntityCert::try_from(&c.chain[0]).is_err(),
                expected == "malformed"
            );
            println!("{i} {} {} {} {category}", c.kind, c.name, c.ms);
            categories.extend_from_slice(category.as_bytes());
            categories.push(0);
        }
        println!("{chain_der} {trust_der} {config} {}", hash([categories]));
        return;
    }
    let rounds: usize = args[1].parse().unwrap();
    assert!(rounds > 0);
    let dir = args
        .get(2)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut results = Vec::with_capacity(rounds * 128);
    perf_ctl(dir, b"enable\n");
    let start = Instant::now();
    for _ in 0..rounds {
        match row {
            "anchors" => results.push(std::hint::black_box(anchors(&trust)).len() as u8),
            "parse" => {
                for c in &cases {
                    results.push(u8::from(EndEntityCert::try_from(&c.chain[0]).is_ok()));
                }
            }
            "verify" => {
                for c in &cases {
                    results.push(verdict(verify(c, &roots)).0);
                }
            }
            _ => panic!("unknown row"),
        }
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir, b"disable\n");
    let units = rounds * if row == "anchors" { 64 } else { 128 };
    let digest = hash([results]);
    println!("{{\"row\":\"{row}\",\"rounds\":{rounds},\"units\":{units},\"chains\":128,\"anchors\":64,\"digest\":\"{digest}\",\"der\":\"{chain_der}\",\"trust\":\"{trust_der}\",\"config\":\"{config}\",\"setup_ns\":{setup_ns},\"kernel_ns\":{ns}}}");
}
