use super::snapshot::{self, Entry, Files, Input, VERSION};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

fn checker_hex() -> String {
    "a".repeat(64)
}

#[test]
fn remote_test_snapshot_relative_and_binding_validate_in_sealed_hirsel() {
    snapshot::relative("workspace/main.hirsel").unwrap();
    snapshot::relative("a/b/c").unwrap();
    for bad in [
        "", "/abs", "a//b", "a/./b", "a/../b", "a/", "a\\b", ".", "..",
    ] {
        assert!(snapshot::relative(bad).is_err(), "{bad:?}");
    }
    snapshot::binding("data").unwrap();
    assert!(snapshot::binding("a/b").is_err());
    assert!(snapshot::binding("").is_err());
}

#[test]
fn remote_test_snapshot_input_validate_checks_version_hex_roots_order_and_budget() {
    let base = || Input {
        version: VERSION,
        checker: checker_hex(),
        member: String::new(),
        options: Vec::new(),
        goal: None,
        failed: None,
        fixtures: BTreeSet::from(["alpha".to_owned()]),
        directories: BTreeSet::from(["fixtures/alpha/sub".to_owned()]),
        files: vec![
            Entry {
                path: "fixtures/alpha/sub/a.txt".to_owned(),
                bytes: 5,
                digest: "0".repeat(64),
            },
            Entry {
                path: "workspace/main.hirsel".to_owned(),
                bytes: 10,
                digest: "0".repeat(64),
            },
        ],
    };
    base().validate().unwrap();

    let mut bad_version = base();
    bad_version.version = 1;
    assert!(
        bad_version
            .validate()
            .unwrap_err()
            .to_string()
            .contains("version")
    );

    let mut bad_checker = base();
    bad_checker.checker = "A".repeat(64);
    assert!(
        bad_checker
            .validate()
            .unwrap_err()
            .to_string()
            .contains("checker")
    );

    let mut bad_dir = base();
    bad_dir.directories.insert("fixtures/beta/sub".to_owned());
    assert!(
        bad_dir
            .validate()
            .unwrap_err()
            .to_string()
            .contains("declared fixture")
    );

    let mut bad_order = base();
    bad_order.files.reverse();
    assert!(
        bad_order
            .validate()
            .unwrap_err()
            .to_string()
            .contains("unique and ordered")
    );

    let mut bad_root = base();
    bad_root.files.push(Entry {
        path: "zz/extra.hirsel".to_owned(),
        bytes: 1,
        digest: "0".repeat(64),
    });
    assert!(
        bad_root
            .validate()
            .unwrap_err()
            .to_string()
            .contains("declared root")
    );

    let mut bad_budget = base();
    bad_budget.files[0].bytes = snapshot::BYTES;
    bad_budget.files[1].bytes = 1;
    assert!(
        bad_budget
            .validate()
            .unwrap_err()
            .to_string()
            .contains("byte limit")
    );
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
