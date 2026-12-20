//! Scoped reads over a query image against the shared local-read corpus, which the TS client's
//! local laws read too.
#[path = "support/bindings.rs"]
mod bindings;
#[path = "support/image.rs"]
mod image;

use bindings::{Bound, Demand, Disclosure, Read, Scope, Slot, SlotDescriptor, SlotKind, access};
use hirsel_client::codec::CodecError;
use hirsel_client::protocol::{Coverage, Group, KeySpan, Row, SlotCover};
use image::{Image, ImageError};
use serde_json::Value;

hirsel_guard::install!();

const CORPUS: &str = include_str!("../../../tools/sdk-bindings/client/tests/local-reads.json");

const CARDS: Slot<u64, u64, access::Keyed> = Slot::new(0);
const COMMENTS: Slot<u64, u64, access::Opaque> = Slot::new(1);
const FEED: Slot<u64, u64, access::Log> = Slot::new(2);
const TITLE: Slot<(), u64, access::Cell> = Slot::new(3);
const NOTES: Slot<u64, u64, access::Log> = Slot::new(4);

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes(value: &Value) -> Option<Vec<u8>> {
    value.as_str().map(hex)
}

fn slots(corpus: &Value) -> Vec<SlotDescriptor> {
    corpus["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|slot| SlotDescriptor {
            name: match slot["name"].as_str().unwrap() {
                "cards" => "cards",
                "comments" => "comments",
                "feed" => "feed",
                "title" => "title",
                "notes" => "notes",
                other => panic!("unknown corpus slot {other}"),
            },
            kind: match slot["kind"].as_str().unwrap() {
                "table" => SlotKind::Table,
                "log" => SlotKind::Log,
                "cell" => SlotKind::Cell,
                other => panic!("unknown slot kind {other}"),
            },
            disclosure: if slot["disclosed"].as_bool().unwrap() {
                Disclosure::Disclosed
            } else {
                Disclosure::Opaque
            },
        })
        .collect()
}

fn group(value: &Value) -> Group {
    let rows = value["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| Row {
            slot: u16::try_from(row["slot"].as_u64().unwrap()).unwrap(),
            key: bytes(&row["key"]).unwrap(),
            value: bytes(&row["value"]),
        })
        .collect();
    let covers = value["covers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cover| SlotCover {
            slot: u16::try_from(cover["slot"].as_u64().unwrap()).unwrap(),
            cover: match cover["cover"]["tag"].as_str().unwrap() {
                "Opaque" => Coverage::Opaque,
                _ => Coverage::Covered(
                    cover["cover"]["spans"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|span| KeySpan {
                            lo: bytes(&span[0]),
                            hi: bytes(&span[1]),
                        })
                        .collect(),
                    cover["cover"]["tail"].as_u64(),
                ),
            },
        })
        .collect();
    match value["tag"].as_str().unwrap() {
        "Complete" => Group::Complete(1, Vec::new(), rows, covers),
        _ => Group::Delta(1, None, rows, Vec::new(), covers),
    }
}

fn bound(value: &Value) -> Bound<u64> {
    match value["tag"].as_str().unwrap() {
        "Included" => Bound::Included(value["key"].as_u64().unwrap()),
        "Excluded" => Bound::Excluded(value["key"].as_u64().unwrap()),
        _ => Bound::Unbounded,
    }
}

fn answer<T: Into<Value>>(index: u16, read: Result<Read<T>, CodecError>) -> Value {
    match read.unwrap() {
        Read::Known(value) => serde_json::json!({"tag": "Known", "value": value.into()}),
        Read::NeedsData(demand) => {
            assert_eq!(demand, Demand { slot: index });
            serde_json::json!({"tag": "NeedsData"})
        }
    }
}

fn read(scope: &impl Scope, read: &Value) -> Value {
    let slot = read["slot"].as_str().unwrap();
    let key = || read["key"].as_u64().unwrap();
    let n = || read["n"].as_u64().unwrap();
    let range = || (bound(&read["lo"]), bound(&read["hi"]));
    match (read["op"].as_str().unwrap(), slot) {
        ("rows", "cards") => answer(0, scope.rows(CARDS)),
        ("rows", "comments") => answer(1, scope.rows(COMMENTS)),
        ("rows", "notes") => answer(4, scope.rows(NOTES)),
        ("point", "cards") => answer(0, scope.point(CARDS, &key())),
        ("point", "feed") => answer(2, scope.point(FEED, &key())),
        ("range", "cards") => {
            let (lo, hi) = range();
            answer(0, scope.range(CARDS, lo, hi))
        }
        ("range", "notes") => {
            let (lo, hi) = range();
            answer(4, scope.range(NOTES, lo, hi))
        }
        ("tail", "feed") => answer(2, scope.tail(FEED, n())),
        ("tail", "notes") => answer(4, scope.tail(NOTES, n())),
        ("cell", "title") => answer(3, scope.cell(TITLE)),
        (op, slot) => panic!("no typed read {op} on {slot}"),
    }
}

#[test]
fn image_scope_answers_the_shared_local_read_corpus() {
    let corpus: Value = serde_json::from_str(CORPUS).unwrap();
    let slots = slots(&corpus);
    let mut image: Option<Image> = None;
    for (version, step) in (1..).zip(corpus["steps"].as_array().unwrap()) {
        let next = Image::apply(image.as_ref(), version, &group(&step["group"])).unwrap();
        let scope = next.scope(&slots).unwrap();
        for case in step["reads"].as_array().unwrap() {
            assert_eq!(
                read(&scope, case),
                case["answer"],
                "version {version}: {case}"
            );
        }
        image = Some(next);
    }
}

#[test]
fn image_scope_refuses_coverage_the_declared_slots_cannot_carry() {
    let corpus: Value = serde_json::from_str(CORPUS).unwrap();
    let slots = slots(&corpus);
    for case in corpus["refused"].as_array().unwrap() {
        let image = Image::apply(None, 1, &group(&case["group"])).unwrap();
        let refused = match image.scope(&slots) {
            Err(ImageError::CoverOnOpaqueSlot(_)) => "CoverOnOpaqueSlot",
            Err(ImageError::TailOnNonLog(_)) => "TailOnNonLog",
            Err(ImageError::UnknownSlot(_)) => "UnknownSlot",
            Err(other) => panic!("unexpected refusal {other:?}"),
            Ok(_) => "accepted",
        };
        assert_eq!(refused, case["error"], "{case}");
    }
}

#[cfg(hirsel_tap)]
#[test]
fn tap_gap_discards_only_affected_images() {
    use hirsel_client::protocol::{Publication, PublishedBatch, PublishedGap};
    use hirsel_client::tap::TapProjection;

    let mut projection = TapProjection::default();
    projection.fold(&Publication::Batch(PublishedBatch {
        version: Some(7),
        groups: vec![
            Group::Complete(1, vec![0xaa], vec![], vec![]),
            Group::Complete(2, vec![0xbb], vec![], vec![]),
        ],
        fates: vec![],
    }));
    assert_eq!(projection.images[&1].value, "aa");
    projection.fold(&Publication::Gap(PublishedGap {
        after: Some(7),
        handles: vec![1],
        fates: vec![],
    }));
    assert!(!projection.images.contains_key(&1));
    assert_eq!(projection.images[&2].value, "bb");
    assert_eq!(projection.version, Some(7));
}
