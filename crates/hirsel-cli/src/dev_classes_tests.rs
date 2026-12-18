//! The developer's class approval: an approval covers exactly the reviewed lines, and nothing
//! a source declares widens it.
use super::Error;
use super::classes::{Answer, Record, Review, decode_widened, settle, widened, widened_input};
use crate::launcher::session::Wire;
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

fn requests(lines: Vec<ClassLine>) -> Vec<(String, Vec<ClassLine>)> {
    vec![("hub".into(), lines)]
}

fn prompt(answer: &str) -> Answer<Cursor<Vec<u8>>, Sink> {
    Answer::Prompt(Cursor::new(answer.as_bytes().to_vec()), std::io::sink())
}

fn quiet(_: &Review) -> std::io::Result<()> {
    Ok(())
}

/// Each single-field change names the field the Catalog checks it by, and only what the
/// Catalog's `dev_excess` admits is inside: a binding with fewer values is another binding,
/// while dropping a whole binding or bounding an unbounded memory narrows.
#[test]
fn each_widening_names_its_field_and_narrowing_stays_inside() {
    let held = line("items");
    let mut cases: Vec<(&str, fn(&mut ClassLine))> = vec![
        ("roots", |l| {
            l.code = Code::Published(vec![[1; 32], [3; 32]], 4)
        }),
        ("publications", |l| {
            l.code = Code::Published(vec![[1; 32], [2; 32]], 5)
        }),
        ("class", |l| l.code = Code::Pinned([1; 32])),
        ("ceiling", |l| l.ceiling.other[0].values.push("c".into())),
        ("ceiling", |l| {
            l.ceiling.other[0].values.pop();
        }),
        ("ceiling", |l| l.ceiling.other[0].kind = GrantKind::Clock),
        ("ceiling", |l| {
            l.ceiling.cores = Some(CoreAllowances { dedicated: 3 })
        }),
        ("children", |l| l.children = 4),
        ("memory", |l| l.memory = Some(1 << 21)),
        ("memory", |l| l.memory = None),
        ("asset_bytes", |l| l.asset_bytes = 11),
        ("room", |l| l.room = None),
        ("fork", |l| l.fork = Some(true)),
        ("origin", |l| {
            l.origin = Some(ClassOrigin::Suffix("*.dev.test".into()))
        }),
        ("retire", |l| l.retire = Disposal::Delete),
        ("delegation", |l| {
            l.delegation = Some(crate::operator::Delegation {
                rights: vec![crate::operator::PlaceRight::List],
                depth: 1,
                births: 1,
                retained_bytes: 0,
                templates: 0,
                builds: 0,
            })
        }),
        ("net_allowances", |l| {
            l.net_allowances = Some(NetAllowances {
                tcp_kernel_bytes: 1,
                udp_kernel_bytes: 1,
                busy_poll_us: 0,
                hw_timestamps: false,
            })
        }),
    ];
    for (field, change) in cases.drain(..) {
        let mut checked = held.clone();
        change(&mut checked);
        assert_eq!(widened(&checked, Some(&held)), [field], "{field}");
    }
    assert_eq!(widened(&held, None), ["class"]);
    let mut narrower = held.clone();
    narrower.code = Code::Published(vec![[2; 32]], 1);
    narrower.ceiling.other.clear();
    narrower.ceiling.cores = None;
    narrower.children = 1;
    narrower.memory = Some(1);
    narrower.asset_bytes = 0;
    assert!(widened(&narrower, Some(&held)).is_empty());
    let mut unbounded = held.clone();
    unbounded.memory = None;
    assert!(widened(&held, Some(&unbounded)).is_empty());
}

#[test]
fn reviewed_policy_is_visible_and_bound_to_the_verdict() {
    let mut record = Held::default();
    let mut asked = line("sites");
    asked.origin = Some(ClassOrigin::Suffix("*.apps.example".into()));
    asked.net_allowances = Some(NetAllowances {
        tcp_kernel_bytes: 4096,
        udp_kernel_bytes: 256,
        busy_poll_us: 2,
        hw_timestamps: true,
    });
    let review = Review::new(&record, &requests(vec![asked.clone()])).unwrap();
    let event = review.event();
    let text = event["lines"][0].as_str().unwrap();
    for field in [
        "*.apps.example",
        "asset_bytes=10",
        "tcp_kernel_bytes: 4096",
        "udp_kernel_bytes: 256",
        "busy_poll_us: 2",
        "hw_timestamps: true",
    ] {
        assert!(text.contains(field), "{text}");
    }
    asked.asset_bytes += 1;
    let changed = Review::new(&record, &requests(vec![asked])).unwrap();
    let stale = Answer::<Empty, Sink>::Digest(review.digest);
    let error = settle(&changed, &mut record, stale, quiet).unwrap_err();
    assert!(error.to_string().contains("names another review"));
    assert_eq!(record.approvals, 0);
}

/// The first approval records the reviewed lines; the same lines on the next start review
/// clear and settle without asking.
#[test]
fn an_approval_covers_later_starts_without_asking() {
    let mut record = Held::default();
    let asked = requests(vec![line("items"), line("rooms")]);
    let review = Review::new(&record, &asked).unwrap();
    assert!(!review.is_clear());
    settle(&review, &mut record, prompt("approve\n"), quiet).unwrap();
    assert_eq!(record.lines["hub"], asked[0].1);

    let again = Review::new(&record, &asked).unwrap();
    assert!(again.is_clear());
    let mut announced = false;
    let unanswerable = Answer::<Empty, Sink>::None;
    settle(&again, &mut record, unanswerable, |_| {
        announced = true;
        Ok(())
    })
    .unwrap();
    assert!(!announced);
    assert_eq!(record.approvals, 1);
}

/// A widened source is refused before any start unless answered: no answer, a refusal at the
/// prompt, or a digest of another review all leave the record as it was.
#[test]
fn a_widened_source_is_refused_and_the_record_kept() {
    let mut record = Held::default();
    let first = requests(vec![line("items")]);
    let review = Review::new(&record, &first).unwrap();
    settle(&review, &mut record, prompt("approve\n"), quiet).unwrap();

    let mut wider = line("items");
    wider.children = 9;
    let edited = requests(vec![wider, line("added")]);
    let review = Review::new(&record, &edited).unwrap();
    let fields = review
        .widened
        .iter()
        .map(|w| (w.class.as_str(), w.field))
        .collect::<Vec<_>>();
    assert_eq!(fields, [("items", "children"), ("added", "class")]);
    let stale = Review::new(&Held::default(), &first).unwrap().digest;
    for answer in [Answer::None, prompt("refuse\n"), Answer::Digest(stale)] {
        let err = settle(&review, &mut record, answer, quiet).unwrap_err();
        assert!(err.to_string().contains(&review.digest), "{err}");
        assert_eq!(record.lines["hub"], first[0].1);
    }
    assert_eq!(record.approvals, 1);

    let answer = Answer::<Empty, Sink>::Digest(review.digest.clone());
    settle(&review, &mut record, answer, quiet).unwrap();
    assert_eq!(record.lines["hub"], edited[0].1);
}

/// Only members with a widened line are pending, and an approval records only those.
#[test]
fn an_approval_records_only_pending_members() {
    let mut record = Held::default();
    record.lines.insert("kept".into(), vec![line("items")]);
    let asked = vec![
        ("kept".into(), vec![line("items")]),
        ("hub".into(), vec![line("rooms")]),
    ];
    let review = Review::new(&record, &asked).unwrap();
    assert!(review.widened.iter().all(|w| w.member == "hub"));
    settle(&review, &mut record, prompt("approve\n"), quiet).unwrap();
    assert_eq!(record.approvals, 1);
    assert_eq!(record.lines["hub"], asked[1].1);
}

#[test]
fn pinned_review_binds_the_recipe_and_delegated_target() {
    let mut record = Held::default();
    let mut manager = line("workers");
    manager.code = Code::Pinned([0x42; 32]);
    manager.ceiling.other = vec![CeilingBinding {
        kind: GrantKind::Places,
        parameter: Some("parts".into()),
        values: vec!["pieces".into()],
    }];
    let review = Review::new(&record, &requests(vec![manager.clone()])).unwrap();
    assert!(
        review.event()["lines"][0]
            .as_str()
            .unwrap()
            .contains(&"42".repeat(32))
    );
    settle(&review, &mut record, prompt("approve\n"), quiet).unwrap();
    assert!(
        Review::new(&record, &requests(vec![manager.clone()]))
            .unwrap()
            .is_clear()
    );
    let held = Review::new(&record, &requests(vec![manager.clone()])).unwrap();
    let stale = Answer::<Empty, Sink>::Digest("0".repeat(64));
    assert!(
        settle(&held, &mut record, stale, quiet)
            .unwrap_err()
            .to_string()
            .contains("names another review")
    );
    let same = Answer::<Empty, Sink>::Digest(review.digest.clone());
    settle(&held, &mut record, same, quiet).unwrap();
    for field in ["recipe", "ceiling"] {
        let mut changed = manager.clone();
        if field == "recipe" {
            changed.code = Code::Pinned([0x43; 32]);
        } else {
            changed.ceiling.other[0].values[0] = "other".into();
        }
        let next = Review::new(&record, &requests(vec![changed])).unwrap();
        assert_eq!(next.widened[0].field, field);
        let stale = Answer::<Empty, Sink>::Digest(review.digest.clone());
        assert!(
            settle(&next, &mut record, stale, quiet)
                .unwrap_err()
                .to_string()
                .contains("names another review")
        );
        assert_eq!(record.lines["hub"], [manager.clone()]);
        assert_eq!(record.approvals, 1);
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

#[test]
fn wire_framing_preserves_bytes_and_refuses_corrupt_replies() {
    use hirsel_core_ids::encoding::encode_fixed;

    fn put_u64(out: &mut Vec<u8>, v: u64) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        put_u64(out, bytes.len() as u64);
        out.extend_from_slice(bytes);
    }

    let checked = line("items");
    let mut approved = line("items");
    approved.children = 2;

    let mut want_none = vec![0u8];
    put_bytes(&mut want_none, &checked.encode());
    want_none.push(0);
    assert_eq!(widened_input(&checked, None), want_none);

    let mut want_some = vec![0u8];
    put_bytes(&mut want_some, &checked.encode());
    want_some.push(1);
    put_bytes(&mut want_some, &approved.encode());
    assert_eq!(widened_input(&checked, Some(&approved)), want_some);

    let mut record = Held::default();
    record.lines.insert("kept".into(), vec![approved.clone()]);
    let mut multi = line("rooms");
    multi.ceiling.other.push(CeilingBinding {
        kind: GrantKind::Clock,
        parameter: None,
        values: vec!["utc".into()],
    });
    let reqs: Vec<(String, Vec<ClassLine>)> = vec![
        ("kept".into(), vec![checked.clone()]),
        ("hub".into(), vec![multi.clone()]),
    ];
    let mut want_review = vec![1u8];
    put_u64(&mut want_review, reqs.len() as u64);
    for (member, lines) in &reqs {
        put_bytes(&mut want_review, member.as_bytes());
        put_u64(&mut want_review, lines.len() as u64);
        for l in lines {
            put_bytes(&mut want_review, &l.encode());
            put_bytes(
                &mut want_review,
                l.ceiling.lines().collect::<Vec<_>>().join(", ").as_bytes(),
            );
        }
        let held = record.approved(member).unwrap();
        put_u64(&mut want_review, held.len() as u64);
        for l in &held {
            put_bytes(&mut want_review, &l.encode());
        }
    }
    assert_eq!(Review::encode(&record, &reqs).unwrap(), want_review);

    let mut ok_widened = vec![0u8];
    ok_widened.extend(encode_fixed(&vec![0u8, 13u8]).unwrap());
    assert_eq!(
        decode_widened(&ok_widened).unwrap(),
        ["class", "net_allowances"]
    );
    for len in 0..ok_widened.len() {
        assert!(decode_widened(&ok_widened[..len]).is_err(), "len={len}");
    }
    let mut trailing_widened = ok_widened.clone();
    trailing_widened.push(0);
    assert!(decode_widened(&trailing_widened).is_err());
    for bad in [
        vec![1, 0, 0, 0, 0, 0, 0, 0, 0],
        vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 14],
        vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 255],
        vec![0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    ] {
        assert!(decode_widened(&bad).is_err(), "{bad:?}");
    }

    let ok_review_body = (
        true,
        "ab".repeat(32),
        vec![1u64],
        vec![(1u64, "rooms".to_owned(), 5u8)],
        vec!["hub/rooms".to_owned()],
    );
    let mut ok_review = vec![0u8];
    ok_review.extend(encode_fixed(&ok_review_body).unwrap());
    let decoded = Review::decode(&reqs, &ok_review).unwrap();
    assert_eq!(decoded.digest, "ab".repeat(32));
    assert!(!decoded.is_clear());
    assert_eq!(decoded.widened.len(), 1);
    assert_eq!(decoded.widened[0].field, "children");

    for len in 0..ok_review.len() {
        assert!(
            Review::decode(&reqs, &ok_review[..len]).is_err(),
            "len={len}"
        );
    }
    let mut bad_tag = ok_review.clone();
    bad_tag[0] = 1;
    assert!(Review::decode(&reqs, &bad_tag).is_err());
    let mut bad_bool = ok_review.clone();
    bad_bool[1] = 2;
    assert!(Review::decode(&reqs, &bad_bool).is_err());
    let mut trailing_review = ok_review.clone();
    trailing_review.push(0);
    assert!(Review::decode(&reqs, &trailing_review).is_err());
    let mut bad_utf8 = ok_review.clone();
    bad_utf8[10] = 0xff;
    assert!(Review::decode(&reqs, &bad_utf8).is_err());

    let reply_with = |pending: Vec<u64>, widened: Vec<(u64, String, u8)>| {
        let mut out = vec![0u8];
        out.extend(
            encode_fixed(&(
                false,
                "cd".repeat(32),
                pending,
                widened,
                Vec::<String>::new(),
            ))
            .unwrap(),
        );
        out
    };
    for bad in [
        reply_with(vec![reqs.len() as u64], vec![]),
        reply_with(vec![u64::MAX], vec![]),
        reply_with(vec![], vec![(reqs.len() as u64, "x".into(), 0)]),
        reply_with(vec![], vec![(u64::MAX, "x".into(), 0)]),
        reply_with(vec![], vec![(0, "x".into(), 14)]),
        reply_with(vec![], vec![(0, "x".into(), 255)]),
        vec![0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    ] {
        assert!(Review::decode(&reqs, &bad).is_err(), "{bad:?}");
    }
}
