use super::hex;

// A source's manifest (launch.md "Source by content"): the CLI derives it from the tree
// it sends, and the platform decodes the same bytes (launcher_wire.hirsel's manifest
// vector), so a digest or a field order that differs between the two fails here.
#[test]
fn manifest_vector() {
    let tree = super::super::super::admit::Tree {
        package: ".".into(),
        grants: vec!["G".into()],
        dirs: vec!["d".into()],
        files: vec![("a".into(), vec![1, 2])],
        required_entries: vec![(2, vec![0xaa, 0xbb])],
    };
    assert_eq!(
        tree.manifest(),
        hex(
            "010000002e010000000100000047010000000100000064010000000200000002000000aabb01000000010000006120000000a12871fee210fb8619291eaea194581cbd2531e4b23759d225f6806923f632220200000000000000"
        )
    );
}
