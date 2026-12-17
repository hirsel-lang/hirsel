use super::*;
use history::{Budget, Frame, History, Ledger, Receipt, Scope, Source};
use session::{DeskAsker, Group, Role, Writer};

#[derive(Default)]
struct Observer {
    received: Mutex<Vec<(Source, u64, Vec<u8>)>>,
    closed: Mutex<Vec<Source>>,
    gaps: Mutex<Vec<Source>>,
}

impl Ledger for Observer {
    fn scope(&self, member: &str, store: (u64, u64)) -> Option<Scope> {
        assert_eq!(store, (5, 6));
        Some(Scope {
            session: 11,
            member: if member == "g" { 12 } else { 13 },
            epoch: 14,
        })
    }
    fn frame(&self, source: Source, frame: Frame<'_>, budget: &Budget) {
        assert!(budget.used() >= frame.total);
        self.received
            .lock()
            .unwrap()
            .push((source, frame.offset, frame.data.to_vec()));
    }
    fn gap(&self, source: Source) {
        self.gaps.lock().unwrap().push(source);
    }
    fn closed(&self, source: Source) {
        self.closed.lock().unwrap().push(source);
    }
}

fn timing() -> DevTiming {
    DevTiming {
        desk_timeline_bytes: 8192,
        poll: Duration::ZERO,
        ..DevTiming::resolve(&mut Default::default(), None).unwrap()
    }
}

fn ready() -> PlaceReady {
    PlaceReady {
        version: 7,
        store_hi: 5,
        store_lo: 6,
        release: vec![4; 32],
        ready_ns: 1,
        ingress_sockets: 2,
        read: vec![],
        describe: vec![],
    }
}

fn response(open: u64, grant: u64, total: u64, data: &[u8]) -> Vec<u8> {
    let mut body = Writer(vec![0]);
    for value in [
        open,
        1,
        grant,
        u64::from(total > 0),
        u64::from(total > 0),
        total,
    ] {
        body.u64(value);
    }
    body.bytes(data);
    body.0
}

fn request(route: &mut history::Route, activation: u64, op: u8) -> (u64, u64, u64, u64) {
    let command = route.issue().unwrap().encode();
    assert_eq!(&command[..4], &10u32.to_le_bytes());
    assert_eq!(&command[12..20], &[0, 0, 0, 0, 65, 0, 0, 0]);
    let num = |at| u64::from_le_bytes(command[at..at + 8].try_into().unwrap());
    assert_eq!((num(20), num(28), num(36)), (11, 12, 14));
    assert_eq!((num(52), num(60), command[68]), (activation, 1, op));
    (num(4), num(44), num(69), num(77))
}

#[test]
fn unfunded_packed_history_keeps_no_grant_or_pending_route() {
    let timing = DevTiming {
        desk_timeline_bytes: 2048,
        ..timing()
    };
    let history = History::new(timing.desk_timeline_bytes, Arc::new(Observer::default())).unwrap();
    let budget = history.budget();
    let base = budget.used();
    assert!(history.catalogued("g", &ready(), timing).is_none());
    assert_eq!(budget.used(), base);
    let now = Instant::now();
    assert!(budget.synced(now, now));
}

#[test]
fn history_sync_waits_for_the_sealed_prefix_and_a_fresh_status() {
    let observer = Arc::new(Observer::default());
    let history = History::new(8192, observer.clone()).unwrap();
    let mut route = history.open("g", &ready(), timing()).unwrap();
    let since = Instant::now();
    let synced = || history.budget().synced(since, Instant::now());
    let (ask, open, grant, _) = request(&mut route, 7, 0);
    route.answer(ask, &response(open, grant, 3, &[]));
    assert!(!synced());
    let (ask, _, _, _) = request(&mut route, 7, 2);
    route.answer(ask, &response(open, grant, 3, b"abc"));
    assert_eq!(observer.received.lock().unwrap()[0].2, b"abc");
    let (ask, _, _, _) = request(&mut route, 7, 3);
    route.answer(ask, &response(open, grant, 0, &[]));
    assert!(!synced());
    let (ask, _, _, _) = request(&mut route, 7, 1);
    route.answer(ask, &response(open, grant, 0, &[]));
    assert!(synced());
    let later = Instant::now() + Duration::from_secs(1);
    assert!(!history.budget().synced(later, Instant::now()));
}

#[test]
fn shared_cap_fences_draining_grants_until_proven_release() {
    let observer = Arc::new(Observer::default());
    let history = History::new(8192, observer.clone()).unwrap();
    let budget = history.budget();
    let base = budget.used();
    let mut a = history.open("g", &ready(), timing()).unwrap();
    let (ask, open, grant, _) = request(&mut a, 7, 0);
    a.answer(ask, &response(open, grant, 0, &[]));
    a.drain();
    let (ask, _, _, _) = request(&mut a, 7, 1);
    a.answer(ask, &response(open, grant, 0, &[]));
    let (close, _, _, _) = request(&mut a, 7, 4);
    let mut b = history.open("other", &ready(), timing()).unwrap();
    let held = budget.reserve(8192 - budget.used()).unwrap();
    assert!(history.open("g", &ready(), timing()).is_none());
    assert!(budget.reserve(1).is_none());
    assert!(budget.reserve(u64::MAX).is_none());
    a.answer(close - 1, &response(open, 0, 0, &[]));
    a.answer(close, &response(open + 1, 0, 0, &[]));
    a.answer(close, &response(open, grant, 0, &[]));
    assert_eq!(budget.used(), 8192);
    assert!(observer.closed.lock().unwrap().is_empty());
    a.answer(close, &response(open, 0, 0, &[]));
    a.answer(close, &response(open, 0, 0, &[]));
    assert_eq!(budget.used(), 8192 - grant);
    assert_eq!(observer.closed.lock().unwrap().len(), 1);
    drop((a, held));
    b.teardown();
    drop(b);
    assert_eq!((budget.used(), budget.peak()), (base, 8192));
}

#[test]
fn packed_replacement_routes_only_the_accepted_open_and_published_activation() {
    let observer = Arc::new(Observer::default());
    let history = History::new(8192, observer.clone()).unwrap();
    let base = history.budget().used();
    let dir = tempfile::tempdir().unwrap();
    let mut launcher =
        Launcher::package_dev(hirsel_compiler_id::IDENTITY, dir.path(), Default::default())
            .unwrap();
    launcher.dev = Some(CatalogLink::default());
    let child = Child {
        group: Group {
            name: "g".into(),
            incarnation: 2,
        },
        role: Role::Serving(5),
    };
    let approval = approval::ClassApproval::default();
    let mut packed = Packed {
        launcher,
        members: BTreeMap::new(),
        ended: BTreeMap::new(),
        timing: timing(),
        history: BTreeMap::from([("g".into(), history.clone())]),
        state: dir.path().to_owned(),
        started: (1, approval.headroom(1).unwrap()),
        approval,
        _staged: None,
    };
    let send = |packed: &mut Packed, reply| {
        packed
            .launcher
            .apply_notices(vec![ChildNotice::Reply(child.clone(), reply)]);
        packed.events()
    };
    let ask = |packed: &mut Packed, version, op| {
        request(
            packed.serving("g").unwrap().history.as_mut().unwrap(),
            version,
            op,
        )
    };
    for expected in [1, 2] {
        packed.members.insert(
            "g".into(),
            Serving {
                child: Some(child.clone()),
                desk: None,
                history: history.catalogued("g", &ready(), timing()),
            },
        );
        let (id, open, grant, _) = ask(&mut packed, 7, 0);
        assert_eq!(open, expected);
        let wrong = HostReply::History(id, response(open - 1, grant, 3, &[]));
        assert!(send(&mut packed, wrong).is_empty());
        assert!(
            packed
                .serving("g")
                .unwrap()
                .history
                .as_mut()
                .unwrap()
                .issue()
                .is_none()
        );
        assert!(
            send(
                &mut packed,
                HostReply::History(id, response(open, grant, 3, &[]))
            )
            .is_empty()
        );
        assert!(packed.launcher.take_events().is_empty());
        send(
            &mut packed,
            HostReply::StageDeclined(session::StageDecline::Busy),
        );
        let (id, _, size, offset) = ask(&mut packed, 7, 2);
        assert_eq!((size, offset), (3, 0));
        send(&mut packed, HostReply::Staged(8, vec![]));
        send(
            &mut packed,
            HostReply::History(id, response(open, grant, 3, b"a")),
        );
        let (id, _, size, offset) = ask(&mut packed, 7, 2);
        assert_eq!((size, offset), (2, 1));
        send(&mut packed, HostReply::Published);
        send(
            &mut packed,
            HostReply::History(id, response(open, grant, 3, b"bc")),
        );
        let (id, _, consumed, last) = ask(&mut packed, 8, 3);
        assert_eq!((consumed, last), (3, 1));
        send(&mut packed, HostReply::Staged(9, vec![]));
        send(&mut packed, HostReply::Published);
        send(
            &mut packed,
            HostReply::History(id, response(open, grant, 0, &[])),
        );
        ask(&mut packed, 9, 1);
        packed
            .launcher
            .apply_notices(vec![ChildNotice::Event(Event::Ended(
                child.clone(),
                session::End {
                    status: Status::Signal(libc::SIGKILL),
                    report: None,
                    readable: false,
                    oom_kills: None,
                    ordered_stop: false,
                },
            ))]);
        packed.events();
        packed.launcher.take_events();
        assert_eq!(history.budget().used(), base);
    }
    let seen = observer.received.lock().unwrap();
    assert_eq!(
        seen.iter()
            .map(|(s, at, bytes)| (s.open, *at, bytes.as_slice()))
            .collect::<Vec<_>>(),
        [
            (1, 0, &b"a"[..]),
            (1, 1, b"bc"),
            (2, 0, b"a"),
            (2, 1, b"bc")
        ]
    );
}

#[test]
fn dedicated_grant_is_absent_when_disabled_and_returned_on_crash() {
    use std::os::unix::fs::PermissionsExt;
    let observer = Arc::new(Observer::default());
    assert!(History::new(0, observer.clone()).is_none());
    let history = History::new(8192, observer.clone()).unwrap();
    let base = history.budget().used();
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let host = work.join("host");
    std::fs::write(&host, crate::launcher::laws::INGRESS).unwrap();
    std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o755)).unwrap();
    let place = work.join("place");
    std::fs::write(&place, r#"#!/usr/bin/env python3
import os, select, struct, sys
wire = os.fdopen(4, "r+b", buffering=0)
wire.write(open("ready","rb").read())
assert wire.read(8) == struct.pack("<II", 4, 4)
if sys.argv[1] == "0":
    assert not select.select([wire], [], [], 0.3)[0]
    sys.exit(0)
def request(op):
    size, = struct.unpack("<I",wire.read(4))
    tag, ask, operator, length, session, member, epoch, opened, activation, serial, code, value, offset = struct.unpack("<IQIIQQQQQQBQQ",wire.read(size))
    assert (tag, operator, length, session, member, epoch, activation, serial, code) == (10,0,65,11,12,14,7,1,op)
    return ask, opened, value, offset
def answer(data):
    body = struct.pack("<BQQQQQQI",0,opened,1,grant,1,1,3,len(data)) + data
    wire.write(struct.pack("<IIQI",16 + len(body),39,ask,len(body)) + body)
ask, opened, grant, offset = request(0)
assert 0 < grant < 8192 and offset == 0
answer(b"")
ask, current, amount, offset = request(2)
assert (current, amount, offset) == (opened,3,0)
answer(b"xyz")
ask, current, amount, last = request(3)
assert (current, amount, last) == (opened,3,1)
os._exit(23)
"#).unwrap();
    std::fs::set_permissions(&place, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut opened = Vec::new();
    write_frame(&mut opened, &HostReply::Opened(ready())).unwrap();
    std::fs::write(work.join("ready"), opened).unwrap();
    let store = File::open(work).unwrap();
    for cap in [0, 8192] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut ingress = DevIngress::start(Some(&host), work, Some("g")).unwrap();
        ingress.set_history(history.clone());
        let timing = DevTiming {
            desk_timeline_bytes: cap,
            poll: Duration::from_millis(5),
            ..timing()
        };
        let open = |ingress: &mut DevIngress, command: Command| {
            super::super::open(
                command,
                work,
                (ingress, &listener, 1),
                work,
                store.as_raw_fd(),
                |_| Ok(()),
                timing,
                None,
                None,
                || false,
            )
        };
        if cap > 0 {
            for name in ["HIRSEL_RECORD", "HIRSEL_RECORD_ID", "HIRSEL_REPLAY"] {
                let mut cmd = Command::new(&place);
                cmd.env(name, "unused");
                assert_eq!(
                    open(&mut ingress, cmd).err().unwrap().to_string(),
                    "dev history cannot record or replay a tape"
                );
                assert_eq!(history.budget().used(), base);
            }
        }
        let mut cmd = Command::new(&place);
        cmd.arg(cap.to_string());
        let Open::Ready(Some(mut child), _) = open(&mut ingress, cmd).unwrap() else {
            panic!("dedicated open failed")
        };
        assert_eq!(history.budget().used() > base, cap != 0);
        let deadline = Instant::now() + timing.ready;
        let status = loop {
            if let Some(status) = child.exited().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(timing.poll);
        };
        assert_eq!(status, Status::Code(if cap == 0 { 0 } else { 23 }));
        assert_eq!(history.budget().used(), base);
    }
    let source = observer.closed.lock().unwrap()[0];
    assert_eq!(source.open, 1);
    assert_eq!(
        *observer.received.lock().unwrap(),
        [(source, 0, b"xyz".to_vec())]
    );
}

#[test]
fn production_control_cannot_install_even_an_operator_grant() {
    let mut rig = crate::launcher::laws::rig(&[]);
    let child = Child {
        group: crate::launcher::laws::group(),
        role: Role::Serving(1),
    };
    for asker in [DeskAsker::Caller(1, b"alice".to_vec()), DeskAsker::Operator] {
        let events = rig.ask(Request::Command(
            child.clone(),
            HostCommand::History(1, asker, vec![0; 65]),
        ));
        assert_eq!(
            events,
            [Event::Placed(
                child.clone(),
                HostReply::Refused("history requires a private dev open".into())
            )]
        );
    }
    assert!(HostCommand::decode(&[10, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0]).is_err());
    rig.launcher.apply_notices(vec![ChildNotice::Reply(
        child,
        HostReply::History(1, vec![1]),
    )]);
    assert!(rig.launcher.take_events().is_empty());
}

#[test]
fn receipt_preserves_original_occurrence_caller_and_inputs() {
    let mut w = Writer::default();
    for n in [37, 5, 6] {
        w.u64(n);
    }
    w.u32(3);
    for n in [41, 7, 91, 2] {
        w.u64(n);
    }
    w.0.push(1);
    w.u64(8);
    w.bytes(b"notes/save");
    w.bytes(b"hello");
    w.0.push(9);
    w.bytes(b"alice");
    for n in [42, 123, 456] {
        w.u64(n);
    }
    w.bytes(b"trace");
    w.bytes(b"ok");
    let r = Receipt::decode(&w.0).unwrap();
    assert_eq!(
        (
            r.image_serial,
            r.head,
            r.activation,
            r.connection,
            r.ordinal,
            r.position
        ),
        (37, 41, 7, 91, 2, 8)
    );
    assert_eq!(
        (r.issuer, r.subject, r.args, r.outcome),
        (9, &b"alice"[..], &b"hello"[..], &b"ok"[..])
    );
    assert_eq!((r.call_version, r.at, r.seed), (42, 123, 456));
    for n in 0..w.0.len() {
        assert!(Receipt::decode(&w.0[..n]).is_err());
    }
    w.0[44..52].fill(0);
    assert!(Receipt::decode(&w.0).is_err());
}

#[test]
fn lost_ack_reconciles_the_original_prefix_without_publishing_twice() {
    let observer = Arc::new(Observer::default());
    let history = History::new(8192, observer.clone()).unwrap();
    let mut route = history
        .open(
            "g",
            &ready(),
            DevTiming {
                ready: Duration::ZERO,
                ..timing()
            },
        )
        .unwrap();
    let (ask, open, grant, _) = request(&mut route, 7, 0);
    route.answer(ask, &response(open, grant, 3, &[]));
    let (ask, _, _, _) = request(&mut route, 7, 2);
    route.answer(ask, &response(open, grant, 3, b"xyz"));
    let (lost, _, _, _) = request(&mut route, 7, 3);
    let (probe, _, _, _) = request(&mut route, 7, 1);
    route.answer(lost, &response(open, grant, 0, &[]));
    route.answer(probe, &response(open, grant, 3, &[]));
    let (ack, _, bytes, serial) = request(&mut route, 7, 3);
    assert_eq!((bytes, serial), (3, 1));
    route.answer(ack, &response(open, grant, 0, &[]));
    assert_eq!(observer.received.lock().unwrap().len(), 1);
    route.teardown();
}

#[test]
fn cutover_refusal_preserves_credit_and_a_missing_commit_fences_history() {
    let observer = Arc::new(Observer::default());
    let history = History::new(8192, observer.clone()).unwrap();
    let mut route = history.open("g", &ready(), timing()).unwrap();
    let used = history.budget().used();
    let (ask, open, grant, _) = request(&mut route, 7, 0);
    route.answer(ask, &response(open, grant, 0, &[]));
    let (ask, _, _, _) = request(&mut route, 7, 1);
    let mut refusal = vec![0; 53];
    refusal[0] = 4;
    route.answer(ask, &refusal);
    route.replacement(&HostReply::Staged(8, vec![]));
    route.replacement(&HostReply::Published);
    let (ask, _, _, _) = request(&mut route, 8, 1);
    let mut gap = response(open, grant, 0, &[]);
    gap[0] = 9;
    route.answer(ask, &gap);
    let (close, _, _, _) = request(&mut route, 8, 4);
    assert_eq!(observer.gaps.lock().unwrap()[0].open, open);
    assert!(observer.received.lock().unwrap().is_empty());
    assert_eq!(history.budget().used(), used);
    route.answer(close, &response(open, 0, 0, &[]));
    assert_eq!(history.budget().used(), used - grant);
}
