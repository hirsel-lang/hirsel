use super::calls::CallRecord;
use super::history::CallJoin;
use super::history::{DevHistory, Frame, History, Ledger, Source};
use crate::eval::desk::{DeskReply, DeskRequest, Refusal, decode, encode};
use crate::launcher::session::{DeskBoundary, DeskTarget};
use hirsel_core_ids::hex;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const STORE: (u64, u64) = (0x11, 0x22);
const MEMBER: &str = "app";

pub(super) type Rows = Vec<(&'static [u8], Vec<u8>)>;

enum Block {
    Rows(u64, Rows),
    Splice {
        stamp: u64,
        serial: u64,
        first: u64,
        count: u64,
    },
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn image(head: u64, wall_ms: u64, rows: u64, blocks: &[Block]) -> Vec<u8> {
    image_of(STORE, head, wall_ms, rows, blocks)
}

fn image_of(store: (u64, u64), head: u64, wall_ms: u64, rows: u64, blocks: &[Block]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&store.0.to_le_bytes());
    out.extend_from_slice(&store.1.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&head.to_le_bytes());
    out.extend_from_slice(&wall_ms.to_le_bytes());
    out.extend_from_slice(&1u64.to_le_bytes());
    out.push(0);
    out.extend_from_slice(&7u32.to_le_bytes());
    out.extend_from_slice(&8u32.to_le_bytes());
    put_bytes(&mut out, b"counter");
    out.extend_from_slice(&1u64.to_le_bytes());
    out.extend_from_slice(&(rows + 1).to_le_bytes());
    put_bytes(&mut out, b"catalog-key");
    put_bytes(&mut out, b"catalog-record");
    put_bytes(&mut out, b"t");
    put_bytes(&mut out, b"t");
    out.extend_from_slice(&[0; 20]); // Table, Public, empty revision, key and schema list
    out.extend_from_slice(&rows.to_le_bytes());
    out.extend_from_slice(&[0; 9]); // zero charge, not tiered
    out.extend_from_slice(&(blocks.len() as u64).to_le_bytes());
    for block in blocks {
        match block {
            Block::Rows(stamp, rows) => {
                out.extend_from_slice(&[0, 0]);
                out.extend_from_slice(&stamp.to_le_bytes());
                out.extend_from_slice(&(rows.len() as u64).to_le_bytes());
                let mut body = Vec::new();
                for (key, value) in rows {
                    put_bytes(&mut body, key);
                    put_bytes(&mut body, value);
                }
                put_bytes(&mut out, &body);
            }
            Block::Splice {
                stamp,
                serial,
                first,
                count,
            } => {
                out.extend_from_slice(&[1, 0]);
                out.extend_from_slice(&stamp.to_le_bytes());
                out.extend_from_slice(&0u64.to_le_bytes());
                let mut body = Vec::new();
                body.extend_from_slice(&serial.to_le_bytes());
                body.extend_from_slice(&7u32.to_le_bytes());
                body.extend_from_slice(&first.to_le_bytes());
                body.extend_from_slice(&count.to_le_bytes());
                put_bytes(&mut out, &body);
            }
        }
    }
    out
}

fn single(head: u64, wall_ms: u64, rows: Rows) -> Vec<u8> {
    single_of(STORE, head, wall_ms, rows)
}

pub(super) fn single_of(store: (u64, u64), head: u64, wall_ms: u64, rows: Rows) -> Vec<u8> {
    let n = rows.len() as u64;
    image_of(store, head, wall_ms, n, &[Block::Rows(head, rows)])
}

fn gap_payload(head: u64, wall_ms: u64) -> Vec<u8> {
    let mut out = 0u32.to_le_bytes().to_vec();
    out.extend_from_slice(&head.to_le_bytes());
    out.extend_from_slice(&wall_ms.to_le_bytes());
    out.push(1);
    out
}

struct Call {
    head: u64,
    connection: u64,
    ordinal: u64,
    args: &'static [u8],
    outcome: &'static [u8],
}

pub(super) struct Executed<'a> {
    pub(super) image: u64,
    pub(super) store: (u64, u64),
    pub(super) head: u64,
    pub(super) connection: u64,
    pub(super) ordinal: u64,
    pub(super) position: u64,
    pub(super) entry: &'a [u8],
    pub(super) args: &'a [u8],
    pub(super) subject: &'a [u8],
    pub(super) outcome: &'a [u8],
}

const ENTRY: &[u8] = b"pkg/main/put_row(v1)";
const SUBJECT: &[u8] = b"local";

fn receipt(call: &Call) -> Vec<u8> {
    receipt_of(&Executed {
        image: if call.head == 9 { 2 } else { 1 },
        store: STORE,
        head: call.head,
        connection: call.connection,
        ordinal: call.ordinal,
        position: call.ordinal,
        entry: ENTRY,
        args: call.args,
        subject: SUBJECT,
        outcome: call.outcome,
    })
}

pub(super) fn receipt_of(call: &Executed<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    for word in [call.image, call.store.0, call.store.1] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    for word in [call.head, 3, call.connection, call.ordinal] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.push(0);
    out.extend_from_slice(&call.position.to_le_bytes());
    put_bytes(&mut out, call.entry);
    put_bytes(&mut out, call.args);
    out.push(1);
    put_bytes(&mut out, call.subject);
    for word in [call.head + 1, 1_700_000_000_000, 9] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    put_bytes(&mut out, &[0, 0, 0, 0]);
    put_bytes(&mut out, call.outcome);
    out
}

pub(super) fn outbox(records: &[(u64, u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (serial, kind, payload) in records {
        out.extend_from_slice(&(9 + payload.len() as u64).to_le_bytes());
        out.extend_from_slice(&serial.to_le_bytes());
        out.push(*kind);
        out.extend_from_slice(payload);
    }
    out
}

struct Session {
    ledger: Arc<DevHistory>,
    history: History,
    source: Source,
}

fn session(cap: u64) -> Session {
    let (ledger, history) = DevHistory::start(cap, MEMBER).unwrap();
    let scope = ledger.scope(MEMBER, STORE).unwrap();
    let source = Source {
        scope,
        store: STORE,
        open: 1,
    };
    Session {
        ledger,
        history,
        source,
    }
}

impl Session {
    fn deliver(&self, records: &[(u64, u8, Vec<u8>)]) {
        let data = outbox(records);
        self.frame(records, 0, &data, data.len() as u64);
    }

    fn frame(&self, records: &[(u64, u8, Vec<u8>)], offset: u64, data: &[u8], total: u64) {
        self.ledger.frame(
            self.source,
            Frame {
                first: records.first().unwrap().0,
                last: records.last().unwrap().0,
                total,
                offset,
                data,
            },
            self.history.budget(),
        );
    }

    fn read(&self, pin: u64, target: DeskTarget, keys: &[&[u8]], now: Instant) -> (u64, DeskReply) {
        let frame = encode(&DeskRequest::Get {
            source: "t".into(),
            keys: keys.iter().map(|k| k.to_vec()).collect(),
        })
        .unwrap();
        let (pin, reply) = self.ledger.desk(pin, target, &frame, now);
        (pin, decode(&reply).unwrap())
    }

    fn get(&self, target: DeskTarget, keys: &[&[u8]]) -> DeskReply {
        self.read(0, target, keys, Instant::now()).1
    }
}

fn got(values: &[Option<&[u8]>]) -> DeskReply {
    DeskReply::Got(values.iter().map(|v| v.map(<[u8]>::to_vec)).collect())
}

fn refused(text: &str) -> DeskReply {
    DeskReply::Refused(Refusal::Store(text.into()))
}

#[test]
fn history_frames_cut_anywhere_reassemble_to_the_same_states() {
    let records = vec![
        (
            1,
            0,
            image(
                5,
                1_000,
                3,
                &[
                    Block::Rows(3, vec![(b"a", b"1".to_vec())]),
                    Block::Rows(4, vec![(b"b", b"2".to_vec())]),
                    Block::Rows(5, vec![(b"c", b"3".to_vec())]),
                ],
            ),
        ),
        (
            2,
            0,
            image(
                7,
                2_000,
                3,
                &[
                    Block::Rows(7, vec![(b"a", b"4".to_vec())]),
                    Block::Splice {
                        stamp: 4,
                        serial: 1,
                        first: 1,
                        count: 2,
                    },
                ],
            ),
        ),
    ];
    let data = outbox(&records);
    let total = data.len() as u64;
    for cut in 0..=data.len() {
        let s = session(1 << 20);
        s.frame(&records, 0, &data[..cut], total);
        s.frame(&records, cut as u64, &data[cut..], total);
        let keys: &[&[u8]] = &[b"a", b"b", b"c"];
        assert_eq!(
            s.get(DeskTarget::Version(0, 5), keys),
            got(&[Some(b"1"), Some(b"2"), Some(b"3")]),
            "cut at {cut}"
        );
        assert_eq!(
            s.get(DeskTarget::Version(0, 7), keys),
            got(&[Some(b"4"), Some(b"2"), Some(b"3")]),
            "cut at {cut}"
        );
        assert_eq!(
            s.get(DeskTarget::At(0, 1_500), keys),
            got(&[Some(b"1"), Some(b"2"), Some(b"3")]),
            "cut at {cut}"
        );
    }
}

fn big(head: u64) -> (u64, u8, Vec<u8>) {
    (
        head,
        0,
        single(head, head * 1_000, vec![(b"k", vec![head as u8; 10_000])]),
    )
}

#[test]
fn history_evicts_oldest_first_and_a_live_reader_turns_new_states_into_gaps() {
    let cap = 25_000;
    let s = session(cap);
    for head in 1..=4 {
        s.deliver(&[big(head)]);
        assert!(s.ledger.used().unwrap() <= cap);
    }
    assert!(s.history.budget().peak() <= cap);
    assert_eq!(
        s.get(DeskTarget::Version(0, 4), &[b"k"]),
        got(&[Some(&[4; 10_000])])
    );
    assert_eq!(
        s.get(DeskTarget::Version(0, 3), &[b"k"]),
        got(&[Some(&[3; 10_000])])
    );
    assert_eq!(
        s.get(DeskTarget::Version(0, 2), &[b"k"]),
        refused("BelowFloor")
    );
    assert_eq!(
        s.get(
            DeskTarget::Diff(DeskBoundary::Version(0, 1), DeskBoundary::Latest),
            &[b"k"]
        ),
        refused("BelowFloor: oldest pinned version is 3")
    );

    let s = session(cap);
    s.deliver(&[big(1)]);
    let now = Instant::now();
    let (pin, first) = s.read(0, DeskTarget::Version(0, 1), &[b"k"], now);
    assert_eq!(first, got(&[Some(&[1; 10_000])]));
    for head in 2..=4 {
        s.deliver(&[big(head)]);
    }
    assert_eq!(
        s.get(DeskTarget::Version(0, 2), &[b"k"]),
        got(&[Some(&[2; 10_000])])
    );
    assert_eq!(s.get(DeskTarget::Version(0, 3), &[b"k"]), refused("Gap"));
    assert_eq!(s.get(DeskTarget::Version(0, 4), &[b"k"]), refused("Gap"));
    assert_eq!(
        s.read(pin, DeskTarget::Version(0, 1), &[b"k"], now).1,
        got(&[Some(&[1; 10_000])])
    );
}

#[test]
fn history_reader_refreshes_cannot_hold_a_state_past_its_age() {
    let s = session(25_000);
    s.deliver(&[big(1)]);
    let now = Instant::now();
    let start = now.checked_sub(Duration::from_secs(700)).unwrap();
    let (pin, _) = s.read(0, DeskTarget::Version(0, 1), &[b"k"], start);
    let mut last = DeskReply::Counted(0);
    for step in 1..=14 {
        last = s
            .read(
                pin,
                DeskTarget::Latest,
                &[b"k"],
                start + Duration::from_secs(50 * step),
            )
            .1;
    }
    assert_eq!(last, DeskReply::Refused(Refusal::SnapshotExpired));
    for head in 2..=3 {
        s.deliver(&[big(head)]);
    }
    assert_eq!(
        s.get(DeskTarget::Version(0, 3), &[b"k"]),
        got(&[Some(&[3; 10_000])])
    );
    assert_eq!(
        s.get(DeskTarget::Version(0, 1), &[b"k"]),
        refused("BelowFloor")
    );
}

#[test]
fn desk_diff_last_pins_both_captured_states_on_the_first_frame() {
    use super::control::{Server, State, desk_exchange};

    let s = session(1 << 20);
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::new(None, serde_json::json!({}));
    state.set_history(s.ledger.clone());
    let _server = Server::start(dir.path(), state).unwrap();
    let frame = encode(&DeskRequest::Get {
        source: "t".into(),
        keys: vec![b"k".to_vec()],
    })
    .unwrap();
    let read = |pin, target| {
        let (pin, reply) =
            desk_exchange(dir.path().to_str().unwrap(), pin, target, &frame).unwrap();
        (pin, decode::<DeskReply>(&reply).unwrap())
    };
    assert_eq!(read(0, DeskTarget::DiffLast), (0, refused("NoData")));
    let row = |v| (v, 0, single(v, v * 1000, vec![(b"k", vec![v as u8])]));
    s.deliver(&[row(1), row(2)]);
    let (pin, head) = read(0, DeskTarget::DiffLast);
    assert_ne!(pin, 0);
    assert_eq!(head, got(&[Some(&[2])]));
    s.deliver(&[row(3)]);
    assert_eq!(read(pin, DeskTarget::DiffBase), (pin, got(&[Some(&[1])])));
    assert_eq!(read(pin, DeskTarget::DiffLast), (pin, head));
    assert_eq!(read(0, DeskTarget::DiffLast).1, got(&[Some(&[3])]));
}

#[test]
fn history_gaps_fence_versions_and_times_between_neighbours() {
    let low = || (1, 0, single(2, 1_000, vec![(b"a", b"low".to_vec())]));
    let high = |serial| (serial, 0, single(6, 2_000, vec![(b"a", b"high".to_vec())]));

    let s = session(1 << 20);
    s.deliver(&[low(), (2, 2, gap_payload(4, 1_500)), high(3)]);
    assert_eq!(
        s.get(DeskTarget::Version(0, 2), &[b"a"]),
        got(&[Some(b"low")])
    );
    assert_eq!(
        s.get(DeskTarget::Version(0, 6), &[b"a"]),
        got(&[Some(b"high")])
    );
    assert_eq!(s.get(DeskTarget::Version(0, 4), &[b"a"]), refused("Gap"));
    assert_eq!(
        s.get(DeskTarget::At(0, 1_200), &[b"a"]),
        got(&[Some(b"low")])
    );
    assert_eq!(s.get(DeskTarget::At(0, 1_700), &[b"a"]), refused("Gap"));
    assert_eq!(s.get(DeskTarget::At(0, 2_500), &[b"a"]), refused("Future"));
    assert_eq!(s.get(DeskTarget::Version(0, 9), &[b"a"]), refused("Future"));
    assert_eq!(s.get(DeskTarget::DiffLast, &[b"a"]), refused("Gap"));

    let s = session(1 << 20);
    s.deliver(&[low()]);
    s.ledger.gap(s.source);
    s.deliver(&[high(2)]);
    assert_eq!(s.get(DeskTarget::Version(0, 4), &[b"a"]), refused("Gap"));

    let s = session(1 << 20);
    s.deliver(&[low(), high(2)]);
    assert_eq!(
        s.get(DeskTarget::Version(0, 4), &[b"a"]),
        refused("VersionAbsent")
    );
    assert_eq!(s.get(DeskTarget::DiffLast, &[b"a"]), got(&[Some(b"high")]));
}

fn record(s: &Session, call: &Call, args: &[u8], outcome: &[u8]) -> CallRecord {
    let seq = call.connection * 10 + call.ordinal;
    s.ledger.correlate(
        seq,
        CallJoin {
            session: s.ledger.session(),
            open: s.source.open,
            connection: call.connection,
            ordinal: call.ordinal,
            kind: Some(0),
            position: Some(call.ordinal),
            entry: s.ledger.identity(ENTRY.to_vec()).unwrap(),
        },
    );
    CallRecord {
        seq,
        entry_path: "pkg/main/put_row".into(),
        entry_kind: "Transact".into(),
        args_hex: hex::encode(args),
        args_json: None,
        pre_call_version: None,
        post_call_version: None,
        caller_issuer: 1,
        caller_subject_hex: hex::encode(SUBJECT),
        outcome_tag: "Returned".into(),
        outcome_hex: Some(hex::encode(outcome)),
        outcome_json: None,
        duration_ns: 1,
        recorded_at_ms: 1,
        trace_hex: None,
    }
}

fn lease_head(s: &Session, record: &CallRecord) -> Result<u64, String> {
    s.ledger
        .lease_call(record, Instant::now())
        .map(|lease| lease.image().head())
        .map_err(|why| why.0)
}

#[test]
fn history_calls_lease_exactly_their_own_receipt_or_are_refused() {
    let s = session(1 << 20);
    let calls = [
        Call {
            head: 5,
            connection: 1,
            ordinal: 1,
            args: b"x",
            outcome: b"r1",
        },
        Call {
            head: 9,
            connection: 1,
            ordinal: 2,
            args: b"x",
            outcome: b"r2",
        },
        Call {
            head: 9,
            connection: 2,
            ordinal: 1,
            args: b"x",
            outcome: b"r3",
        },
        Call {
            head: 5,
            connection: 2,
            ordinal: 2,
            args: b"y",
            outcome: b"r4",
        },
        Call {
            head: 9,
            connection: 2,
            ordinal: 2,
            args: b"y",
            outcome: b"r4",
        },
        Call {
            head: 6,
            connection: 3,
            ordinal: 1,
            args: b"z",
            outcome: b"r5",
        },
    ];
    let mut records = vec![
        (1, 0, single(5, 1_000, vec![(b"a", b"1".to_vec())])),
        (2, 0, single(9, 2_000, vec![(b"a", b"2".to_vec())])),
    ];
    records.extend((3..).zip(&calls).map(|(serial, c)| (serial, 1, receipt(c))));
    s.deliver(&records);

    let exact = |c: &Call| record(&s, c, c.args, c.outcome);
    assert_eq!(lease_head(&s, &exact(&calls[0])), Ok(5));
    assert_eq!(lease_head(&s, &exact(&calls[1])), Ok(9));
    assert_eq!(lease_head(&s, &exact(&calls[2])), Ok(9));
    {
        let lease = |c| s.ledger.lease_call(&exact(c), Instant::now()).unwrap();
        let first = lease(&calls[1]);
        assert!(first.same_read(&lease(&calls[1])));
        // Same image, different execution receipt or an unbound latest read.
        assert!(!first.same_read(&lease(&calls[2])));
        assert!(!first.same_read(&s.ledger.lease_latest(Instant::now()).unwrap()));
    }
    for _ in 0..20 {
        assert_eq!(lease_head(&s, &exact(&calls[0])), Ok(5));
    }

    let refusal = |r: &CallRecord| lease_head(&s, r).unwrap_err();
    assert!(refusal(&record(&s, &calls[0], b"other", b"r1")).contains("arguments"));
    assert!(refusal(&record(&s, &calls[0], b"x", b"other")).contains("outcome"));
    assert!(refusal(&exact(&calls[3])).contains("ambiguous"));
    assert!(refusal(&exact(&calls[5])).contains("no execution receipt"));
    let mut thrown = exact(&calls[0]);
    thrown.outcome_tag = "Thrown".into();
    assert!(refusal(&thrown).contains("did not return"));
    let mut foreign = exact(&calls[0]);
    foreign.seq = 0;
    assert!(refusal(&foreign).contains("no proved history join"));
    let moved = exact(&calls[0]);
    s.ledger.correlate(
        moved.seq,
        CallJoin {
            session: s.ledger.session(),
            open: s.source.open,
            connection: 1,
            ordinal: 1,
            kind: Some(0),
            position: Some(7),
            entry: s.ledger.identity(ENTRY.to_vec()).unwrap(),
        },
    );
    assert!(refusal(&moved).contains("position"));

    let held = s
        .ledger
        .lease_call(&exact(&calls[1]), Instant::now())
        .unwrap();
    s.ledger.rotate();
    assert!(!s.ledger.holds(&held, Instant::now()));
    assert!(refusal(&exact(&calls[1])).contains("restored or reset"));
}
