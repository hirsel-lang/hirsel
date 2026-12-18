use super::snapshot::{Files, Input, VERSION};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

fn checker_hex() -> String {
    "a".repeat(64)
}

#[test]
fn remote_test_snapshot_capture_encode_and_materialize_round_trip() {
    let src = tempfile::tempdir().unwrap();
    let fix = tempfile::tempdir().unwrap();
    fs::write(src.path().join("main.hirsel"), b"pub fn main() {}\n").unwrap();
    fs::create_dir(fix.path().join("sub")).unwrap();
    fs::write(fix.path().join("sub/data.txt"), b"hello").unwrap();

    let mut fixtures = BTreeMap::new();
    fixtures.insert("alpha".to_owned(), fix.path());
    let (files, member) = Files::capture(src.path(), &fixtures).unwrap();
    assert_eq!(member, "");
    let encoded = files
        .encode(
            checker_hex(),
            member,
            vec!["--laws".to_owned()],
            None,
            None,
            BTreeSet::from(["alpha".to_owned()]),
        )
        .unwrap();

    let dst = tempfile::tempdir().unwrap();
    let (input, id) = Input::materialize(dst.path(), encoded.body.as_slice()).unwrap();
    assert_eq!(id, encoded.id);
    assert_eq!(input.version, VERSION);
    assert_eq!(
        fs::read(dst.path().join("workspace/main.hirsel")).unwrap(),
        b"pub fn main() {}\n"
    );
    assert_eq!(
        fs::read(dst.path().join("fixtures/alpha/sub/data.txt")).unwrap(),
        b"hello"
    );
}
