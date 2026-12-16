use super::*;
use hirsel_core_ids::hex;

fn release() -> ReleaseStatement {
    ReleaseStatement {
        lineage: Lineage {
            origin: Origin::parse("https://pkg.hirsel.ai").unwrap(),
            scope: "pkg.hirsel.ai/ada".into(),
            genesis: [0x11; 32],
        },
        scoped_name: "pkg.hirsel.ai/ada/notes".into(),
        version: "1.2.3+build.7".into(),
        root: AppRoot([0x22; 32]),
        declarations: DeclarationDigest([0x33; 32]),
        requirements: Requirements {
            language: Core::new(0, 4, 4),
            compiler: Core::new(0, 4, 4),
            std: [0x44; 32],
            packages: BTreeMap::new(),
            protocols: BTreeSet::from(["app@1".into()]),
        },
    }
}

#[test]
fn shared_release_vector() {
    let statement = release();
    let bytes = hex::decode(concat!(
        "011568747470733a2f2f706b672e68697273656c2e616911706b672e68697273656c2e61692f616461",
        "1111111111111111111111111111111111111111111111111111111111111111",
        "17706b672e68697273656c2e61692f6164612f6e6f7465730d312e322e332b6275696c642e37",
        "2222222222222222222222222222222222222222222222222222222222222222",
        "3333333333333333333333333333333333333333333333333333333333333333",
        "05302e342e3405302e342e34",
        "4444444444444444444444444444444444444444444444444444444444444444",
        "0001056170704031"
    ))
    .unwrap();
    assert_eq!(ReleaseStatement::decode(&bytes).unwrap(), statement);
    assert_eq!(statement.encode().unwrap(), bytes);
    assert_eq!(
        hex::encode(&statement.mapping().unwrap()),
        "bdd21749070b11ead331e1c0bcd33e981088bb461838f8471952bfcb1e0fd641"
    );
    assert_eq!(
        hex::encode(&statement.lineage.digest()),
        "6b524825cbb301ba3ccf63411c5ae9c0478c8f4b8e55961621cec8c8646e7c34"
    );
    for i in 0..bytes.len() {
        assert!(ReleaseStatement::decode(&bytes[..i]).is_err());
    }
    for bad in [&[0x81, 0][..], &[0xff; 10][..]] {
        assert!(ReleaseStatement::decode(&[bad, &bytes[1..]].concat()).is_err());
    }
    assert!(ReleaseStatement::decode(&[&bytes[..], &[0]].concat()).is_err());
}

#[test]
fn immutable_precedence_and_lineage() {
    let old = release();
    let mut next = old.clone();
    for v in [
        "1.2.3",
        "1.2.3+x",
        "1.2.3-rc.11",
        "1.2.2",
        "2.0.0+a..b",
        "2.0.0-01",
    ] {
        next.version = v.into();
        assert!(old.successor(&next).is_err());
    }
    next.version = "2.0.0".into();
    old.successor(&next).unwrap();
    next.lineage.genesis[0] ^= 1;
    assert_eq!(
        old.successor(&next).unwrap_err(),
        "App publisher or name changed"
    );
    next.lineage.scope = "pkg.hirsel.ai/other".into();
    assert!(next.encode().is_err());
}

#[test]
fn signed_registry_vector() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes=hex::decode(concat!(
    "011368747470733a2f2f706b672e6578616d706c650861636d652e646576",
    "ea856e64457205ba462e3fa15fd484bf47122eb084ba1fecc5fada9a2e53b6b7",
    "0d61636d652e6465762f6974656d07312e322e302b61",
    "ebca87a47c71d6a5a49b1256a6a02e8463b1a6c811e152fbb8e146cbbb8027b7",
    "b4add1ff39f0f4ba516d5e894563996772d47257db4681ae8d0cfdcdeefc7f3d",
    "05302e362e3005302e362e303333333333333333333333333333333333333333333333333333333333333333",
    "010773746f72654031444444444444444444444444444444444444444444444444444444444444444401086465736372696265"
    )).unwrap();
    let statement = ReleaseStatement::decode(&bytes).unwrap();
    let mut substituted = bytes.clone();
    substituted.splice(
        1..1 + statement.lineage.encode().len(),
        statement.lineage.digest(),
    );
    assert!(ReleaseStatement::decode(&substituted).is_err());
    assert_eq!(
        hex::encode(&statement.mapping().unwrap()),
        "94415b9d4e328285d4542ee7c23754e164a7608e1e7370cbb00dad4c554dcbaf"
    );
    let subject = r#"["ed25519","11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo="]"#;
    let proof = statement.proof_digest(subject, 1).unwrap();
    assert_eq!(
        hex::encode(&proof),
        "23a50d482de41aab79a7be64e300cd36ff5a4ffe8eaaef55ae685dcf9c89f6fb"
    );
    let key = STANDARD
        .decode("11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo=")
        .unwrap();
    let valid=STANDARD.decode("fxK3kbX0GxhiT3f+AsPm9nZpYnUOND3pajM9a+TMvE/Em3ML4PWCT5JrSla0Yueb9QaBtVkQHt5JDhECq39CAA==").unwrap();
    let raw=STANDARD.decode("7ybdjsLMmv3wsPe1x0cCFkylMDh1y5qDYvRkN6u99bYov02Y2Kr2pH65b5bR7ZAdemiT/LIgzu56S16ShKHOCg==").unwrap();
    let verifier = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key);
    verifier.verify(&proof, &valid).unwrap();
    assert!(verifier.verify(&proof, &raw).is_err());
    assert!(
        verifier
            .verify(&statement.proof_digest(subject, 2).unwrap(), &valid)
            .is_err()
    );
    assert!(
        verifier
            .verify(&statement.proof_digest("[]", 1).unwrap(), &valid)
            .is_err()
    );
}
