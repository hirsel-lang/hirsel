use crate::runtime::env_record_runtime;
use crate::support::{native_options, source_request, workspace};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use hirsel_core_driver::{
    Driver, Meter,
    native::{Backend, ReplayPlan},
    package,
    prelude::*,
};
use hirsel_core_ids::{DefPath, hex};
use hirsel_core_net::SecretGrant;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::tape_run;
use hirsel_tape_format::{Blocks, Decoder, END, FORMAT, Frame, Status, op};
use std::io::Read;

const HKDF: &str = r#"secret.derive_hkdf_sha256(ikm, b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c", info, 42, "mac")"#;
const HKDF_TAG: &str = "f24d157d396fd46cc712da839e284d3daddf384b77873b47c056c590c208f95a";

const SOURCE: &str = r#"
pub fn main(ikm: Secret[Bytes]) -> Result[(), Exit] {
    let info: Bytes = b"\xf0\xf1\xf2\xf3\xf4\xf5\xf6\xf7\xf8\xf9"
    let Ok(key) = DERIVE else {
        return Error(Exit(status: 11))
    }
    let tag = result.unwrap(secret.hmac_sha256(key, b"x"))
    let mut actual: Bytes = list.with_capacity(32)
    let expected: Bytes = b"TAG"
    if !bytebuf.append_inline(mut actual, tag, 0, 32) || actual != expected {
        return Error(Exit(status: 12))
    }
    Ok(())
}
"#;

fn check_tape(tape: &[u8], tag: &str) {
    assert_eq!(FORMAT, 36);
    for secret in [
        vec![0x0b; 22],
        hex::decode("0447cce31ff6978ca7781a387a89de91e4d5cff2b5810f35da277951aa6d820a").unwrap(),
        hex::decode("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5").unwrap(),
        hex::decode(
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
        )
        .unwrap(),
    ] {
        for form in [
            &secret[..],
            hex::encode(&secret).as_bytes(),
            BASE64.encode(&secret).as_bytes(),
        ] {
            assert!(!tape.windows(form.len()).any(|window| window == form));
        }
    }

    let mut input = tape;
    let (mut blocks, _) = Blocks::open(|buf| input.read(buf)).unwrap();
    let mut decoder = Decoder::default();
    let mut calls = Vec::new();
    while let Some((flags, payload)) = blocks.next(|buf| input.read(buf)).unwrap() {
        for frame in decoder.block(payload, flags & END != 0).unwrap() {
            if let Frame::Op {
                op, object, out, ..
            } = frame
                && matches!(op, op::SECRET_KDF | op::SECRET_MAC)
            {
                assert_eq!(object, 0);
                assert_eq!(out.status, Status::Ok);
                if op == op::SECRET_KDF {
                    assert!(out.payload.is_empty());
                } else {
                    assert_eq!(hex::encode(&out.payload), tag);
                }
                calls.push(op);
            }
        }
    }
    assert_eq!(calls, [op::SECRET_KDF, op::SECRET_MAC]);
}

fn record_and_replay(record: Backend, replay: Backend, derive: &str, tag: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ikm");
    std::fs::write(&path, [0x0b; 22]).unwrap();
    let tape = dir.path().join("derive.tape");
    let expected: String = hex::decode(tag)
        .unwrap()
        .iter()
        .map(|b| format!("\\x{b:02x}"))
        .collect();
    let source = SOURCE.replace("DERIVE", derive).replace("TAG", &expected);
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let build = |backend, wording: &str, plan| {
        let root = dir.path().join(wording);
        std::fs::create_dir(&root).unwrap();
        let source = format!("{source}\npub fn caption() -> String {{ \"{wording}\" }}\n");
        let mut request = source_request(&source, &root);
        request.inputs.packages[1] =
            PackageManifest::directory(&workspace().join("core/core"), package("core"), true)
                .unwrap();
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .unwrap();
        assert!(
            product.accepted(),
            "{:?} {:?}",
            product.diagnostics,
            product.incomplete
        );
        let (_, binding) = product.native_entry.as_ref().unwrap();
        let params = &binding.as_ref().unwrap().parameters;
        assert_eq!(params[0].ty, "core@1/core/Secret[core@1/core/List[u8]]");
        let mut options = native_options(backend, &root);
        options.runtime = env_record_runtime();
        options.recording = true;
        options.replay = plan;
        if options.replay.is_none() {
            options.secret_grants =
                vec![SecretGrant::new("ikm", &format!("file:{}", path.display()), "kdf").unwrap()];
        }
        product.build(&entry, &options).unwrap()
    };
    let program = build(record, "original", None);
    let (code, stdout, err) = tape_run(&program.executable, &[], Some(&tape));
    assert_eq!(
        code,
        Some(0),
        "record (11 = derivation refused, 12 = wrong MAC): {err}"
    );
    assert!(stdout.is_empty());
    let bytes = std::fs::read(&tape).unwrap();
    check_tape(&bytes, tag);

    std::fs::remove_file(&path).unwrap();
    let rebuilt = build(
        replay,
        "reworded",
        Some(ReplayPlan {
            path: tape.to_str().unwrap().into(),
            diagnose: false,
        }),
    );
    assert_eq!(program.revision, rebuilt.revision);
    let (code, stdout, err) = tape_run(&rebuilt.executable, &[], None);
    assert!(
        err.lines().any(|line| line == "replay: build differs"),
        "{err}"
    );
    assert!(!err.contains("revision differs"), "{err}");
    assert_eq!(code, Some(0), "replay: {err}");
    assert!(stdout.is_empty());
    assert_eq!(std::fs::read(tape).unwrap(), bytes);
}

#[test]
fn hkdf_rfc5869_cranelift_to_llvm_without_source() {
    record_and_replay(Backend::Cranelift, Backend::Llvm, HKDF, HKDF_TAG);
}

#[test]
fn hkdf_rfc5869_llvm_to_cranelift_without_source() {
    record_and_replay(Backend::Llvm, Backend::Cranelift, HKDF, HKDF_TAG);
}

#[test]
fn hmac_derivation_replays_after_unrelated_source_edit_without_key() {
    record_and_replay(
        Backend::Cranelift,
        Backend::Llvm,
        r#"secret.derive_hmac_sha256(ikm, b"", info, "mac")"#,
        "db53d21d7c4577d0d59a1059593825cadd1bad9123305a55cfe0c77fbf348103",
    );
}
