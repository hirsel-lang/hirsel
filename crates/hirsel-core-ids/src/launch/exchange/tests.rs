use super::*;

#[test]
fn numbered_exchange_literals_bind_direction_birth_and_reply() {
    let rows: std::collections::BTreeMap<_, _> =
        include_str!("../../../testdata/places-exchanges.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split_once('\t').unwrap())
            .collect();
    assert_eq!(
        rows.keys().copied().collect::<Vec<_>>(),
        ["Answer", "Cancel", "ChildWake", "Hub"]
    );
    let birth = b"cbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let id = NonZeroU64::new(0x0102030405060708).unwrap();
    for (name, bytes) in rows {
        let mut wire = crate::hex::decode(bytes).unwrap();
        let message = match name {
            "Hub" | "ChildWake" => Message::Issue {
                slot: 3,
                timeout_ms: 2500,
                target: if name == "Hub" {
                    Target::Hub
                } else {
                    Target::Child { wake: true, birth }
                },
                argument: &[0x34, 0x12],
            },
            "Cancel" => Message::Cancel,
            "Answer" => Message::Answer(&[0, 0x34, 0x12]),
            _ => panic!("unrecognized exchange fixture {name}"),
        };
        let expected = Exchange { id, message };
        assert_eq!(expected.encode().unwrap(), wire);
        assert_eq!(Exchange::decode(&wire[8..]), Some(expected));
        let op = wire[8];
        // An ID-less body, zero ID, extra bytes on an error or a forged start
        // or birth must not be mistaken for another request or another reply.
        let mut old = wire[8..].to_vec();
        old.drain(1..9);
        assert_eq!(Exchange::decode(&old), None);
        match op {
            CHILD => {
                wire[30] = b'A';
                assert_eq!(Exchange::decode(&wire[8..]), None);
                wire[30] = b'c';
                wire[29] = 2;
            }
            ANSWER => wire[17] = 24,
            _ => wire.push(0),
        }
        assert_eq!(Exchange::decode(&wire[8..]), None);
        let mut zero = crate::hex::decode(bytes).unwrap();
        zero[9..17].fill(0);
        assert_eq!(Exchange::decode(&zero[8..]), None);
    }
}
