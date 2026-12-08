use super::*;

fn literal() -> Vec<u8> {
    hirsel_core_ids::hex::decode(
        &include_str!("../../testdata/publication/root-evidence.hex")
            .split_whitespace()
            .collect::<String>(),
    )
    .unwrap()
}

#[test]
fn publication_wire_rejects_partial_unknown_or_reordered_evidence() {
    let bytes = literal();
    let inputs = Inputs {
        tree: [0x11; 32],
        lock: [0x22; 32],
        graph: [0x33; 32],
        recipe: [0x44; 32],
        toolchain: [0x55; 32],
    };
    let expected = RootEvidence {
        inputs,
        rows: vec![
            PinRow {
                id: "local/a@1".into(),
                root: Root([0xaa; 32]),
                usage: PinUse::NeedsApproval,
            },
            PinRow {
                id: "local/b@1".into(),
                root: Root([0xbb; 32]),
                usage: PinUse::SuppliedPure,
            },
        ],
    };
    assert_eq!(RootEvidence::decode(&bytes), Ok(expected.clone()));
    assert_eq!(expected.encode().unwrap(), bytes);
    for cut in 0..bytes.len() {
        assert!(RootEvidence::decode(&bytes[..cut]).is_err());
    }
    for offset in [0, 164, bytes.len() - 1] {
        let mut wrong = bytes.clone();
        wrong[offset] = 9;
        assert!(RootEvidence::decode(&wrong).is_err());
    }
    let mut swapped = bytes.clone();
    swapped[168..].rotate_left(49);
    assert!(RootEvidence::decode(&swapped).is_err());
    let mut extra = bytes;
    extra.push(0);
    assert!(RootEvidence::decode(&extra).is_err());
}

#[test]
fn publication_graph_uses_utf8_sorted_effective_aliases_and_little_endian_ceilings() {
    let mut g = Graph::default();
    g.insert(
        "a@1".into(),
        [2; 32],
        [("z".into(), "b@1".into(), 0x01020304)],
    )
    .unwrap();
    assert!(g.digest().is_err(), "dangling effective identity");
    g.insert("b@1".into(), [3; 32], []).unwrap();
    assert_eq!(
        hirsel_core_ids::hex::encode(&g.digest().unwrap()),
        "75dfe9a778f4fb702fe13d4a7dc5920fe448908ae9f102d6e84a7a5c6b295011"
    );
    assert!(g.insert("a@1".into(), [4; 32], []).is_err());
    let alias = ("z".to_owned(), "b@1".to_owned(), 0);
    assert!(
        g.insert("c@1".into(), [0; 32], [alias.clone(), alias])
            .is_err()
    );
    assert!(RootEvidence::decode(&vec![0; MAX_BYTES + 1]).is_err());
}

#[test]
fn publication_coverage_includes_exact_members_and_unused_published_pins() {
    let a = Root([0xaa; 32]);
    let b = Root([0xbb; 32]);
    let lock = format!(
        r#"pkg_v1.Lock(packages: [
        ("local/app@1", LockRow(kind: Member(version: "1.0.0", dir: "."), edges: ["local/a@1"])),
        ("local/a@1", LockRow(kind: Member(version: "1.0.0", dir: "a", exact_root: Some("{a}")), edges: [])),
        ("lib.example/b@1", LockRow(kind: Published(version: "1.0.0", root: "{b}", source: Store), edges: [])),
    ])"#
    );
    let graph = Graph::default();
    let inputs = Inputs::from_build(
        Sha256::digest(b"public").into(),
        lock.as_bytes(),
        &graph,
        &graph,
        "x86_64",
        [1; 32],
        [2; 32],
        b"green",
    )
    .unwrap();
    let mut evidence = RootEvidence {
        inputs: inputs.clone(),
        rows: vec![
            PinRow {
                id: "lib.example/b@1".into(),
                root: b,
                usage: PinUse::NeedsApproval,
            },
            PinRow {
                id: "local/a@1".into(),
                root: a,
                usage: PinUse::NeedsApproval,
            },
        ],
    };
    evidence.check_inputs(&inputs, lock.as_bytes()).unwrap();
    let mut other = inputs.clone();
    other.tree = Sha256::digest(b"other public request").into();
    assert!(evidence.check_inputs(&other, lock.as_bytes()).is_err());
    assert!(
        evidence
            .check_inputs(&inputs, format!("{lock}\n").as_bytes())
            .is_err()
    );
    evidence.rows.remove(0);
    assert!(evidence.check_inputs(&inputs, lock.as_bytes()).is_err());
}
