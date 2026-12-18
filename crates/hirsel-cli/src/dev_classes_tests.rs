//! Rust boundary controls for `dev_options::classes` (`hirsel.dev-classes.v1` caller, `Record`
//! persistence, `settle` consent/digest/prompt rules, corrupt reply refusal, and `prepare_target`).
//! Pure field-widening, narrowing, and review-line laws live in `compiler/hirsel-guest-eval/dev_classes_laws.hirsel`.
use super::Error;
use super::classes::{Answer, Record, Review, settle};
use crate::operator::{
    CeilingBinding, ClassCeiling, ClassLine, ClassOrigin, ClassRoom, Code, CoreAllowances,
    Disposal, NetAllowances,
};
use hirsel_core_ids::launch::GrantKind;
use std::collections::BTreeMap;
use std::io::{Cursor, Empty, Sink};

#[derive(Default)]
struct Held {
    lines: BTreeMap<String, Vec<ClassLine>>,
    approvals: usize,
}

impl Record for Held {
    fn approved(&self, member: &str) -> Result<Vec<ClassLine>, Error> {
        Ok(self.lines.get(member).cloned().unwrap_or_default())
    }

    fn approve(&mut self, member: &str, lines: &[ClassLine]) -> Result<(), Error> {
        self.approvals += 1;
        self.lines.insert(member.into(), lines.to_vec());
        Ok(())
    }
}

fn line(param: &str) -> ClassLine {
    ClassLine {
        delegation: None,
        param: param.into(),
        code: Code::Published(vec![[1; 32], [2; 32]], 4),
        ceiling: ClassCeiling {
            front: None,
            other: vec![CeilingBinding {
                kind: GrantKind::Dir,
                parameter: None,
                values: vec!["a".into(), "b".into()],
            }],
            cores: Some(CoreAllowances { dedicated: 2 }),
        },
        children: 3,
        memory: Some(1 << 20),
        retire: Disposal::Keep,
        room: Some(ClassRoom::Process),
        fork: Some(false),
        origin: None,
        asset_bytes: 10,
        net_allowances: None,
    }
}

fn prompt(answer: &str) -> Answer<Cursor<Vec<u8>>, Sink> {
    Answer::Prompt(Cursor::new(answer.as_bytes().to_vec()), std::io::sink())
}

fn quiet(_: &Review) -> std::io::Result<()> {
    Ok(())
}

#[test]
fn review_and_settle_enforce_consent_digest_pinned_and_pending_recording() {
    let mut record = Held::default();
    let mut asked = line("sites");
    asked.origin = Some(ClassOrigin::Suffix("*.apps.example".into()));
    asked.net_allowances = Some(NetAllowances {
        tcp_kernel_bytes: 4096,
        udp_kernel_bytes: 256,
        busy_poll_us: 2,
        hw_timestamps: true,
    });
    let first = vec![("hub".to_owned(), vec![asked.clone()])];
    let review = Review::new(&record, &first).unwrap();
    assert!(!review.is_clear());
    let text = review.event()["lines"][0].as_str().unwrap().to_owned();
    assert!(
        text.contains("*.apps.example") && text.contains("hw_timestamps: true"),
        "{text}"
    );

    // First approval writes the record; repeating the same review settles clear without asking.
    settle(&review, &mut record, prompt("approve\n"), quiet).unwrap();
    assert_eq!(record.lines["hub"], first[0].1);
    let again = Review::new(&record, &first).unwrap();
    assert!(again.is_clear());
    let mut announced = false;
    settle(&again, &mut record, Answer::<Empty, Sink>::None, |_| {
        announced = true;
        Ok(())
    })
    .unwrap();
    assert!(!announced && record.approvals == 1);

    // Widening refuses None, prompt refusal, and stale digest without mutating the record.
    let mut wider = asked.clone();
    wider.children = 9;
    let edited = vec![("hub".to_owned(), vec![wider, line("added")])];
    let widened_review = Review::new(&record, &edited).unwrap();
    let fields: Vec<_> = widened_review
        .widened
        .iter()
        .map(|w| (w.class.as_str(), w.field))
        .collect();
    assert_eq!(fields, [("sites", "children"), ("added", "class")]);
    for answer in [
        Answer::None,
        prompt("refuse\n"),
        Answer::Digest(review.digest.clone()),
    ] {
        let err = settle(&widened_review, &mut record, answer, quiet).unwrap_err();
        assert!(err.to_string().contains(&widened_review.digest), "{err}");
        assert_eq!(record.lines["hub"], first[0].1);
    }
    assert_eq!(record.approvals, 1);

    // Matching digest approves only pending members ("kept" stays untouched).
    record.lines.insert("kept".into(), vec![line("items")]);
    let mixed = vec![
        ("kept".to_owned(), vec![line("items")]),
        ("hub".to_owned(), edited[0].1.clone()),
    ];
    let mixed_review = Review::new(&record, &mixed).unwrap();
    assert!(mixed_review.widened.iter().all(|w| w.member == "hub"));
    settle(
        &mixed_review,
        &mut record,
        Answer::<Empty, Sink>::Digest(mixed_review.digest.clone()),
        quiet,
    )
    .unwrap();
    assert_eq!(record.approvals, 2);
    assert_eq!(record.lines["hub"], edited[0].1);

    // Pinned review binds recipe + ceiling even when clear and rejects wrong digests.
    let mut pinned_record = Held::default();
    let mut manager = line("workers");
    manager.code = Code::Pinned([0x42; 32]);
    let pinned_req = vec![("hub".to_owned(), vec![manager.clone()])];
    let pinned = Review::new(&pinned_record, &pinned_req).unwrap();
    assert!(
        pinned.event()["lines"][0]
            .as_str()
            .unwrap()
            .contains(&"42".repeat(32))
    );
    settle(&pinned, &mut pinned_record, prompt("approve\n"), quiet).unwrap();
    let clear_pinned = Review::new(&pinned_record, &pinned_req).unwrap();
    assert!(clear_pinned.is_clear());
    assert!(
        settle(
            &clear_pinned,
            &mut pinned_record,
            Answer::<Empty, Sink>::Digest("0".repeat(64)),
            quiet
        )
        .unwrap_err()
        .to_string()
        .contains("names another review")
    );
    settle(
        &clear_pinned,
        &mut pinned_record,
        Answer::<Empty, Sink>::Digest(pinned.digest),
        quiet,
    )
    .unwrap();
}

#[test]
fn decode_refuses_corrupt_truncated_trailing_bad_bool_and_out_of_range_replies() {
    use hirsel_core_ids::encoding::encode_fixed;

    let reqs = vec![("hub".to_owned(), vec![line("items")])];
    let reply = |flag: u8, pending: Vec<u64>, widened: Vec<(u64, String, u8)>| {
        let mut out = vec![0u8, flag];
        out.extend(
            encode_fixed(&(
                "ab".repeat(32),
                pending,
                widened,
                vec!["hub/items".to_owned()],
            ))
            .unwrap(),
        );
        out
    };
    let ok = reply(1, vec![0], vec![(0, "items".into(), 5)]);
    let decoded = Review::decode(&reqs, &ok).unwrap();
    assert_eq!(decoded.digest, "ab".repeat(32));
    assert_eq!(decoded.widened[0].field, "children");

    for len in 0..ok.len() {
        assert!(
            Review::decode(&reqs, &ok[..len]).is_err(),
            "truncated len={len}"
        );
    }
    let mut bad_tag = ok.clone();
    bad_tag[0] = 1;
    let mut trailing = ok.clone();
    trailing.push(0);
    let mut bad_utf8 = ok.clone();
    bad_utf8[10] = 0xff;
    for bad in [
        bad_tag,
        trailing,
        bad_utf8,
        reply(2, vec![], vec![]),
        reply(0, vec![reqs.len() as u64], vec![]),
        reply(0, vec![u64::MAX], vec![]),
        reply(0, vec![], vec![(reqs.len() as u64, "items".into(), 0)]),
        reply(0, vec![], vec![(u64::MAX, "items".into(), 0)]),
        reply(0, vec![], vec![(0, "items".into(), 14)]),
        reply(0, vec![], vec![(0, "items".into(), 255)]),
        vec![0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    ] {
        assert!(Review::decode(&reqs, &bad).is_err(), "{bad:?}");
    }
}

#[test]
fn preparation_selects_exactly_one_pinned_class_of_one_hub() {
    use super::workspace::prepare_target;
    let open = line("open");
    let mut pinned = line("worker");
    pinned.code = Code::Pinned([5; 32]);
    let lines = [
        (0, "api", &open),
        (1, "api", &pinned),
        (2, "other", &pinned),
    ];
    assert_eq!(
        prepare_target("api/worker", lines.into_iter()).unwrap(),
        (1, "worker".to_owned(), [5; 32])
    );
    for target in ["worker", "unknown/worker", "api/open", "api/worker/"] {
        assert!(prepare_target(target, lines.into_iter()).is_err());
    }
    assert!(prepare_target("api/worker", [lines[1], lines[1]].into_iter()).is_err());
}
