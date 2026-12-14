//! The receive record limit (CLIENT-SPEC, Hello and Pieces) through the real driver against a
//! scripted peer: the offer each Hello carries, and the bound it puts on a Batch carrying a
//! Complete, whole or assembled from Pieces.
use hirsel_client::bindings::{EntryRole, EntryValidation, PlaceConfiguration};
use hirsel_client::codec::{Wire, Writer, decode, encode};
use hirsel_client::frame::Driver;
use hirsel_client::kernel::ClientState;
use hirsel_client::live::{Read, Transport};
use hirsel_client::protocol::{
    Budget, CallCredit, Caller, Completion, DriverRequest, EndReason, Entry, Frame, Group,
    HostCommand, Open, Outcome, Page, Publication, PullResult, QueueLimits, Refusal, Room, Server,
    StepInput, StoreId, Want,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

hirsel_guard::install!();

const RESERVE: u64 = 1 << 12;
const HARD: u64 = 1 << 16;
/// Hard bytes less reserve, the room the receiver holds.
const ROOM: usize = (HARD - RESERVE) as usize;
/// The smallest `socket.max_frame` Runner accepts.
const FRAME_FLOOR: usize = 41_248;
/// Past the frame floor a record of this room may arrive as two Pieces of 24 B header each.
const OFFER: usize = ROOM - 48;
/// The frame limit the Welcome grants, which must fit the same room and so lies below the offer.
const FRAME_LIMIT: u32 = FRAME_FLOOR as u32;

fn query() -> Want {
    Want {
        identity: vec![7; 4],
        args_fp: 0x77,
        result_fp: 0x78,
        recovery: None,
    }
}

fn place() -> PlaceConfiguration {
    PlaceConfiguration {
        digest: Vec::new(),
        target: "records".into(),
        allowance: 0,
        entries: vec![EntryValidation {
            want: query(),
            arguments: |_| Ok(()),
            result: |_| Ok(()),
            slots: Vec::new(),
            role: EntryRole::Query,
        }],
    }
}

fn open(hard: u64) -> HostCommand {
    HostCommand::Open(Open {
        required: Vec::new(),
        hard: Budget {
            bytes: hard,
            work: 1024,
        },
        reserve: Budget {
            bytes: RESERVE,
            work: 64,
        },
    })
}

fn welcome() -> Frame {
    Frame::Welcome(
        Caller {
            issuer: 1,
            subject: b"tester".to_vec(),
        },
        1,
        CallCredit {
            calls: 16,
            byte_count: 1 << 20,
            share_calls: 0,
            share_bytes: 0,
        },
        FRAME_LIMIT,
        65_536,
        Vec::new(),
        String::new(),
        0,
        1_000_000,
        u64::MAX,
        StoreId { hi: 7, lo: 9 },
        3,
        QueueLimits {
            item_bytes: 65_536,
            positions: 64,
            retained_bytes: 1 << 20,
        },
    )
}

#[derive(Default)]
struct Peer {
    inbox: VecDeque<Vec<u8>>,
    offers: Vec<u32>,
    subscribed: Vec<u32>,
    unsubscribed: Vec<u32>,
    drop: bool,
}

impl Peer {
    fn push(&mut self, frame: &Frame) {
        let mut writer = Writer::new(false);
        frame.write(&mut writer).unwrap();
        self.inbox.push_back(writer.finish());
    }
}

/// Hands over every message whole, so the kernel's own bounds are what these laws observe.
struct Scripted(Arc<Mutex<Peer>>, Vec<u8>);

impl Transport for Scripted {
    fn read(&mut self, _: usize) -> Read {
        let mut peer = self.0.lock().unwrap();
        if std::mem::take(&mut peer.drop) {
            return Read::Closed(1006, true);
        }
        match peer.inbox.pop_front() {
            Some(message) => {
                self.1 = message;
                Read::Message
            }
            None => Read::Idle,
        }
    }

    fn message(&self) -> &[u8] {
        &self.1
    }

    fn send(&mut self, payload: &[u8]) {
        let mut peer = self.0.lock().unwrap();
        match decode::<Frame>(payload).unwrap() {
            Frame::Hello(_, _, _, offer) => {
                peer.offers.push(offer);
                peer.push(&welcome());
                peer.push(&Frame::Placed(Entry::Ready(10)));
            }
            Frame::Subscribe(wire, ..) => peer.subscribed.push(wire),
            Frame::Unsubscribe(wire) => peer.unsubscribed.push(wire),
            _ => {}
        }
    }

    fn wait(&mut self, _: Duration) {}

    fn close(&mut self) {}
}

struct Session {
    driver: Driver,
    peer: Arc<Mutex<Peer>>,
    version: u64,
}

impl Session {
    fn open() -> Self {
        Self::with_hard(HARD)
    }

    fn with_hard(hard: u64) -> Self {
        let peer = Arc::new(Mutex::new(Peer::default()));
        let shared = peer.clone();
        let dial = Arc::new(move |_: Option<&[u8]>| {
            Ok(Box::new(Scripted(shared.clone(), Vec::new())) as Box<dyn Transport>)
        });
        let mut driver = Driver::new(place(), 0x5000, dial);
        driver.submit(open(hard)).unwrap();
        let mut session = Self {
            driver,
            peer,
            version: 0,
        };
        session.connected(1);
        session
    }

    /// Pumps until the `count`th connection has its Welcome; the dial runs on its own thread.
    fn connected(&mut self, count: usize) -> Vec<Publication> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut units = Vec::new();
        loop {
            units.extend(self.pump());
            let offered = self.peer.lock().unwrap().offers.len();
            if offered == count
                && !self.driver.state().awaiting_welcome()
                && self.peer.lock().unwrap().inbox.is_empty()
            {
                return units;
            }
            assert!(Instant::now() < deadline, "connection {count}: {units:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn subscribe(&mut self, handle: u32) -> u32 {
        self.driver
            .submit(HostCommand::Subscribe(handle, query(), Vec::new()))
            .unwrap();
        *self.peer.lock().unwrap().subscribed.last().unwrap()
    }

    /// Every unit the host can pull now, each released once read.
    fn pump(&mut self) -> Vec<Publication> {
        let budget = Budget {
            bytes: u64::MAX,
            work: u64::MAX,
        };
        let mut out = Vec::new();
        while let PullResult::Page(Page { id, unit }) = self.driver.frame(&budget) {
            out.push(unit);
            self.driver.release(id);
        }
        out
    }

    fn send(&mut self, frame: &Frame) -> Vec<Publication> {
        self.peer.lock().unwrap().push(frame);
        self.pump()
    }

    /// The next Batch carrying one Complete for `wire`, padded to exactly `size` encoded bytes.
    fn complete(&mut self, wire: u32, size: usize) -> Frame {
        self.version += 1;
        let batch = |value: Vec<u8>| {
            Frame::Batch(
                self.version,
                Server::Holder,
                0,
                vec![Group::Complete(wire, value, Vec::new(), Vec::new())],
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                None,
            )
        };
        let bare = encode(&batch(Vec::new())).unwrap().len();
        let frame = batch(vec![0x5a; size - bare]);
        assert_eq!(encode(&frame).unwrap().len(), size);
        frame
    }

    /// `record` as Pieces of at most `chunk` bytes, sent one by one.
    fn pieces(&mut self, transfer: u64, record: &Frame, chunk: usize) -> Vec<Publication> {
        let bytes = encode(record).unwrap();
        let total = u32::try_from(bytes.len()).unwrap();
        let mut out = Vec::new();
        for (index, data) in bytes.chunks(chunk).enumerate() {
            let offset = u32::try_from(index * chunk).unwrap();
            out.extend(self.send(&Frame::Piece(transfer, total, offset, data.to_vec())));
        }
        out
    }

    /// The peer drops the connection; the host dials again.
    fn reconnect(&mut self) -> Vec<Publication> {
        self.peer.lock().unwrap().drop = true;
        let mut units = self.pump();
        self.driver.submit(HostCommand::Reconnect).unwrap();
        let count = self.peer.lock().unwrap().offers.len() + 1;
        units.extend(self.connected(count));
        units
    }

    fn ended(&self) -> bool {
        self.driver.state().is_ended()
    }
}

fn malformed(units: &[Publication]) -> bool {
    units
        .iter()
        .any(|unit| matches!(unit, Publication::Ended(end) if end.reason == EndReason::Malformed))
}

fn completes(units: &[Publication]) -> Vec<u32> {
    units
        .iter()
        .flat_map(|unit| match unit {
            Publication::Batch(batch) => batch
                .groups
                .iter()
                .filter_map(|group| match group {
                    Group::Complete(handle, ..) => Some(*handle),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn hello_offer(hard: u64) -> u32 {
    let mut state = ClientState::new(place(), 1);
    let mut pending = VecDeque::from([StepInput::Host(open(hard))]);
    while let Some(input) = pending.pop_front() {
        for effect in state.step(input).effects {
            match effect.request {
                DriverRequest::Send(Frame::Hello(_, _, _, offer)) => return offer,
                DriverRequest::Credential => pending.push_back(StepInput::Completed(
                    effect.operation,
                    Completion::Credential(None),
                )),
                DriverRequest::Connect => {
                    pending.push_back(StepInput::Completed(effect.operation, Completion::Done))
                }
                _ => {}
            }
        }
    }
    panic!("no Hello sent");
}

#[test]
fn the_hello_offers_the_largest_record_whose_frames_fit_the_room() {
    // Bug: the offer is the frame limit, the whole room with no room for Piece headers, or wraps
    // past u32::MAX. Oracle: CLIENT-SPEC Hello, each value derived by hand from the room R.
    let floor = FRAME_FLOOR as u64;
    for (room, offer) in [
        (1, 1),
        // One frame at the floor arrives whole.
        (floor, floor),
        // One byte more needs two Pieces, so the room must hold both headers.
        (floor + 1, floor),
        (floor + 49, floor + 1),
        (ROOM as u64, OFFER as u64),
        // Two full floor Pieces; a third byte would need a third header.
        (2 * floor, 2 * (floor - 24)),
        // Eight floor Pieces: 7 × 41,248 + 18,464.
        (307_200, 307_008),
        (1 << 40, u64::from(u32::MAX)),
    ] {
        assert_eq!(u64::from(hello_offer(room + RESERVE)), offer, "room {room}");
    }
}

#[test]
fn a_whole_complete_is_bounded_by_the_offer() {
    // Bug: an unfragmented Complete is checked against nothing but the frame limit, so a record
    // larger than the offer reaches the host. Oracle: CLIENT-SPEC: a Complete past the offer is
    // a protocol error before it is exposed.
    for (size, accepted) in [(OFFER - 1, true), (OFFER, true), (OFFER + 1, false)] {
        let mut session = Session::open();
        assert_eq!(session.peer.lock().unwrap().offers, [OFFER as u32]);
        let wire = session.subscribe(1);
        let frame = session.complete(wire, size);
        let units = session.send(&frame);
        if accepted {
            assert_eq!(completes(&units), [1], "size {size}");
            assert!(!session.driver.state().is_ended(), "size {size}");
        } else {
            assert!(completes(&units).is_empty(), "size {size}");
            assert!(malformed(&units), "size {size}: {units:?}");
        }
    }
}

#[test]
fn pieces_are_bounded_by_the_offer_from_the_first_piece() {
    // Bug: the first Piece's total is checked against the frame limit, which refuses records
    // the offer admits, or only once assembled, after the buffer is taken.
    // Oracle: CLIENT-SPEC Pieces: the first total must not exceed the connection's offer.
    for (size, accepted) in [(OFFER - 1, true), (OFFER, true), (OFFER + 1, false)] {
        let mut session = Session::open();
        let wire = session.subscribe(1);
        let record = session.complete(wire, size);
        let bytes = encode(&record).unwrap();
        let total = u32::try_from(bytes.len()).unwrap();
        let first = Frame::Piece(9, total, 0, bytes[..1000].to_vec());
        let units = session.send(&first);
        if !accepted {
            assert!(malformed(&units), "size {size}: {units:?}");
            continue;
        }
        assert!(units.is_empty(), "size {size}: {units:?}");
        let mut units = Vec::new();
        for offset in (1000..bytes.len()).step_by(20_000) {
            let end = (offset + 20_000).min(bytes.len());
            let piece = Frame::Piece(9, total, offset as u32, bytes[offset..end].to_vec());
            assert!(
                completes(&units).is_empty(),
                "size {size}: visible before the last Piece"
            );
            units.extend(session.send(&piece));
        }
        assert_eq!(completes(&units), [1], "size {size}");
        assert!(!session.ended(), "size {size}");
    }
}

#[test]
fn a_record_at_the_offer_arrives_with_all_its_pieces_queued() {
    // Bug: the offer is the whole room, so a record at the offer whose Pieces all arrive before
    // the first is read needs the room plus their headers. Oracle: CLIENT-SPEC Hello and Pieces;
    // each Piece at the frame floor carries `FRAME_FLOOR - 24` record bytes, which fills the room
    // exactly at the offer.
    for (room, offer) in [(ROOM, OFFER), (307_200, 307_008)] {
        for (size, accepted) in [(offer, true), (offer + 1, false)] {
            let mut session = Session::with_hard(room as u64 + RESERVE);
            assert_eq!(session.peer.lock().unwrap().offers, [offer as u32]);
            let wire = session.subscribe(1);
            let bytes = encode(&session.complete(wire, size)).unwrap();
            let total = u32::try_from(bytes.len()).unwrap();
            let chunk = FRAME_FLOOR - 24;
            let mut queued = 0;
            {
                let mut peer = session.peer.lock().unwrap();
                for (index, data) in bytes.chunks(chunk).enumerate() {
                    let piece = Frame::Piece(3, total, (index * chunk) as u32, data.to_vec());
                    queued += encode(&piece).unwrap().len();
                    peer.push(&piece);
                }
            }
            if accepted {
                assert_eq!(queued, room, "size {size}: the Pieces fill the room");
            }
            let units = session.pump();
            assert_eq!(
                completes(&units).len(),
                usize::from(accepted),
                "size {size}"
            );
            assert_eq!(malformed(&units), !accepted, "size {size}: {units:?}");
        }
    }
}

#[test]
fn a_repair_image_after_a_delta_obeys_the_same_bound() {
    // Bug: only a subscription's first image is bounded; a later Complete replacing it is not.
    // Oracle: CLIENT-SPEC: every Batch carrying a Complete stays within the offer.
    for (size, accepted) in [(OFFER, true), (OFFER + 1, false)] {
        let mut session = Session::open();
        let wire = session.subscribe(1);
        let first = session.complete(wire, 256);
        assert_eq!(completes(&session.send(&first)), [1]);
        let repair = session.complete(wire, size);
        let units = session.pieces(11, &repair, 30_000);
        assert_eq!(
            completes(&units).len(),
            usize::from(accepted),
            "size {size}"
        );
        assert_eq!(malformed(&units), !accepted, "size {size}");
    }
}

#[test]
fn malformed_transfers_end_the_session() {
    // Bug: a Piece that names another transfer, total or offset is spliced into the record.
    // Oracle: CLIENT-SPEC Pieces: one transfer at a time, contiguous, its total fixed.
    let cases: [fn(u32, &[u8]) -> Frame; 4] = [
        |total, rest| Frame::Piece(8, total, 100, rest.to_vec()),
        |total, rest| Frame::Piece(7, total + 1, 100, rest.to_vec()),
        |total, rest| Frame::Piece(7, total, 101, rest.to_vec()),
        |total, _| Frame::Piece(7, total, 100, Vec::new()),
    ];
    for (index, second) in cases.into_iter().enumerate() {
        let mut session = Session::open();
        let wire = session.subscribe(1);
        let bytes = encode(&session.complete(wire, 4096)).unwrap();
        let total = bytes.len() as u32;
        session.send(&Frame::Piece(7, total, 0, bytes[..100].to_vec()));
        assert!(!session.ended(), "case {index}");
        let units = session.send(&second(total, &bytes[100..]));
        assert!(completes(&units).is_empty(), "case {index}");
        assert!(malformed(&units), "case {index}: {units:?}");
    }
}

#[test]
fn a_reset_or_a_loss_discards_the_open_transfer() {
    // Bug: a half-assembled record survives a Reset or a reconnect, so its tail completes it or
    // the next transfer is refused as out of order.
    // Oracle: CLIENT-SPEC Pieces: Reset or loss discards an incomplete transfer.
    let mut session = Session::open();
    let wire = session.subscribe(1);
    let bytes = encode(&session.complete(wire, 4096)).unwrap();
    let total = bytes.len() as u32;
    session.send(&Frame::Piece(7, total, 0, bytes[..100].to_vec()));
    session.version += 1;
    let reset = Frame::Reset(
        session.version,
        Server::Holder,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    session.send(&reset);
    assert!(!session.ended());
    let again = *session.peer.lock().unwrap().subscribed.last().unwrap();
    let fresh = session.complete(again, 4096);
    let units = session.pieces(8, &fresh, 1000);
    assert_eq!(completes(&units), [1], "{units:?}");
    assert!(!malformed(&units));
    assert!(!session.ended());

    let mut session = Session::open();
    let wire = session.subscribe(1);
    let bytes = encode(&session.complete(wire, 4096)).unwrap();
    let total = bytes.len() as u32;
    session.send(&Frame::Piece(7, total, 0, bytes[..100].to_vec()));
    session.reconnect();
    assert!(!session.ended());
    let units = session.send(&Frame::Piece(7, total, 100, bytes[100..].to_vec()));
    assert!(completes(&units).is_empty());
    assert!(malformed(&units), "{units:?}");
}

#[test]
fn a_budget_refusal_ends_only_that_subscription() {
    // Bug: a server that cannot fit one image ends the session, ends its siblings, or the
    // client resubscribes by itself. Oracle: CLIENT-SPEC: Ended(handle, Refused(Budget(Room)))
    // ends that handle alone.
    let mut session = Session::open();
    let first = session.subscribe(1);
    let second = session.subscribe(2);
    let room = Room {
        requested: OFFER as u64 * 2,
        available: OFFER as u64,
    };
    let refused = Outcome::Refused(Refusal::Budget(room));
    let units = session.send(&Frame::Ended(first, refused.clone()));
    assert_eq!(
        units,
        [Publication::Ended(hirsel_client::protocol::PublishedEnd {
            reason: EndReason::Subscription(1, refused),
            fates: Vec::new(),
        })]
    );
    assert!(!session.driver.state().is_ended());
    assert_eq!(session.peer.lock().unwrap().subscribed, [first, second]);
    let image = session.complete(second, OFFER);
    assert_eq!(completes(&session.send(&image)), [2]);
    let stale = session.complete(first, 256);
    assert!(completes(&session.send(&stale)).is_empty());
    assert!(!session.driver.state().is_ended());
}

#[test]
fn unsubscribing_mid_transfer_keeps_the_connection() {
    // Bug: a transfer whose subscription the host dropped breaks the connection, or its image
    // is delivered to the dropped handle. Oracle: CLIENT-SPEC: groups for a dropped
    // subscription are discarded; the transfer itself is still well formed.
    let mut session = Session::open();
    let wire = session.subscribe(1);
    let bytes = encode(&session.complete(wire, 8192)).unwrap();
    let total = bytes.len() as u32;
    session.send(&Frame::Piece(5, total, 0, bytes[..4096].to_vec()));
    session.driver.submit(HostCommand::Unsubscribe(1)).unwrap();
    assert_eq!(session.peer.lock().unwrap().unsubscribed, [wire]);
    let units = session.send(&Frame::Piece(5, total, 4096, bytes[4096..].to_vec()));
    assert!(completes(&units).is_empty());
    assert!(!session.ended());
    assert!(!session.driver.state().is_ended());
}

#[test]
fn a_reconnect_offers_again_and_keeps_the_bound() {
    // Bug: a reconnect sends a stale or missing offer, or lifts the bound it checks.
    // Oracle: CLIENT-SPEC Hello: each connection's Hello carries the offer recomputed for it.
    let mut session = Session::open();
    session.subscribe(1);
    session.reconnect();
    assert_eq!(session.peer.lock().unwrap().offers, [OFFER as u32; 2]);
    let wire = *session.peer.lock().unwrap().subscribed.last().unwrap();
    let frame = session.complete(wire, OFFER + 1);
    assert!(malformed(&session.send(&frame)));
}
