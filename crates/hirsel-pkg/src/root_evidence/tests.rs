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
    assert!(RootEvidence::decode(&vec![0; MAX_BYTES + 1]).is_err());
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
