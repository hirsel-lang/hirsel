use super::super::control::{Change, Effect, Open, Signal};
use super::*;
use crate::launcher::laws::{self, Scripts};
use crate::launcher::pack_host::front::{Exchange, Origin, Publication};
use crate::launcher::session::{FrontEvent, SiteCheck, SiteStatus};
use crate::launcher::session::{PlaceReady, Request, Selection};
use crate::launcher::store_open::ServingOpen;
use crate::launcher::{Launcher, Lifecycle};
use std::io::{Read, Write};
use std::net::Shutdown;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

struct Sink {
    stream: UnixStream,
    available: Arc<AtomicBool>,
    shared: bool,
}

impl Origin for Sink {
    fn try_release(&mut self, data: &[u8]) -> io::Result<usize> {
        self.stream.write(data)
    }

    fn abort(&mut self) -> io::Result<()> {
        if !self.available.load(Ordering::Acquire) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if self.shared {
            Ok(())
        } else {
            self.stream.shutdown(Shutdown::Both)
        }
    }
}

fn restart(rig: laws::Rig) -> (tempfile::TempDir, Launcher<Scripts>) {
    let path = rig.dir.path().join("state");
    // A concurrent test can fork between open and exec and temporarily
    // retain a duplicate of this open file description.
    let lock = rig.launcher._lock.try_clone().unwrap();
    drop(rig.launcher);
    lock.unlock().unwrap();
    let launcher = Launcher::new(&path, Lifecycle::Leader, || Ok(Scripts::default())).unwrap();
    (rig.dir, launcher)
}

fn route() -> Publication {
    Publication {
        birth: laws::group().name,
        incarnation: 1,
        publication: 39,
    }
}

fn selection(generation: u64) -> Selection {
    Selection {
        generation: [3; 32],
        activation: generation,
        assembly: vec![93; 32],
    }
}

fn select(launcher: &mut Launcher<Scripts>, route: &Publication, generation: u64) {
    let child = Child {
        group: route.group(),
        role: Role::Serving(generation),
    };
    let supervisor = &mut launcher.supervisor;
    supervisor
        .control
        .record(Change::Reserved(&child, Some(selection(generation))));
    supervisor.control.record(Change::Started(&child));
    supervisor.control.opening(Open::Expect(
        &child,
        &ServingOpen {
            version: None,
            store: None,
            n_place: 4096,
        },
    ));
    let ready = PlaceReady {
        version: 0,
        store_hi: 44,
        store_lo: 19,
        release: vec![3; 32],
        ready_ns: 1,
        ingress_sockets: 2,
        read: vec![],
        describe: vec![],
    };
    assert!(matches!(
        supervisor.control.opening(Open::Ready(&child, &ready)),
        Some(Effect::OpenChecked(Ok(())))
    ));
    assert!(matches!(
        supervisor.control.opening(Open::Delivered(&child)),
        Some(Effect::AcceptStore(Some(2)))
    ));
    supervisor.select_serving(&child, generation);
    supervisor
        .fronts
        .set_accepting(route.group(), generation + 10, child, false);
}

fn next_serial() -> u64 {
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

fn reserve(
    launcher: &mut Launcher<Scripts>,
    route: &Publication,
    generation: u64,
) -> (Exchange, UnixStream, Arc<AtomicBool>) {
    let (stream, peer) = UnixStream::pair().unwrap();
    stream.set_nonblocking(true).unwrap();
    peer.set_nonblocking(true).unwrap();
    let available = Arc::new(AtomicBool::new(true));
    let exchange = launcher
        .reserve_front(
            route,
            next_serial(),
            generation,
            Box::new(Sink {
                stream,
                available: available.clone(),
                shared: false,
            }),
        )
        .unwrap();
    (exchange, peer, available)
}

fn denied<T>(result: io::Result<T>) {
    assert_eq!(
        result.err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
}

#[test]
fn shared_carrier_survives_group_cut_and_old_operations_cannot_retarget() {
    let mut rig = laws::rig(&[]);
    rig.bind();
    let host = &mut rig.launcher;
    let route = route();
    host.register_front(route.clone(), 12).unwrap();
    select(host, &route, 7);
    let (a, mut a_peer, _) = reserve(host, &route, 7);
    let (pending, mut pending_peer, _) = reserve(host, &route, 7);
    let (stream, mut carrier) = UnixStream::pair().unwrap();
    stream.set_nonblocking(true).unwrap();
    carrier.set_nonblocking(true).unwrap();
    let mut shared = || {
        host.reserve_front(
            &route,
            next_serial(),
            7,
            Box::new(Sink {
                stream: stream.try_clone().unwrap(),
                available: Arc::new(AtomicBool::new(true)),
                shared: true,
            }),
        )
        .unwrap()
    };
    let other = shared();
    let second = shared();
    drop(stream);
    host.classify_front(&a, 12, &selection(7)).unwrap();
    host.admit_front(&a, &selection(7)).unwrap();
    host.classify_front(&second, 12, &selection(7)).unwrap();
    host.admit_front(&second, &selection(7)).unwrap();
    host.classify_front(&other, 13, &selection(7)).unwrap();
    host.admit_front(&other, &selection(7)).unwrap();
    assert_eq!(host.front_output(&other, b"b").unwrap(), 1);
    let mut byte = [0];
    carrier.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"b");
    assert_eq!(host.front_input(&a, b"q").unwrap(), 1);
    let mut accepted = 0;
    let suffix = vec![5; 65536];
    loop {
        match host.front_output(&a, &suffix) {
            Ok(0) => panic!("write made no progress"),
            Ok(n) => accepted += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("{e}"),
        }
    }
    assert!(accepted > 0);
    let stops = host.end_front(&route, 701, &[12]).unwrap();
    assert_eq!(stops.len(), 5);
    denied(host.front_output(&a, b"x"));
    let mut delivered = Vec::new();
    a_peer.read_to_end(&mut delivered).unwrap();
    assert_eq!(delivered, vec![5; accepted]);
    assert_eq!(pending_peer.read(&mut byte).unwrap(), 0);
    denied(host.classify_front(&pending, 13, &selection(7)));
    denied(host.front_input(&a, b"x"));
    denied(host.dispatch_front(&a, &mut byte));
    denied(host.front_output(&second, b"x"));
    assert_eq!(host.front_output(&other, b"c").unwrap(), 1);
    carrier.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"c");
    for proof in &stops {
        assert!(!host.reconcile_front(proof).unwrap().confirmed());
    }
    assert!(
        host.front_policy_committed(&route, 701)
            .unwrap()
            .confirmed()
    );
    let (fresh, mut peer, _) = reserve(host, &route, 7);
    denied(host.classify_front(&fresh, 12, &selection(7)));
    host.classify_front(&fresh, 18, &selection(7)).unwrap();
    host.admit_front(&fresh, &selection(7)).unwrap();
    denied(host.end_front(&route, 701, &[18]));
    assert!(host.end_front(&route, 701, &[12]).unwrap().is_empty());
    assert_eq!(host.front_output(&fresh, b"r").unwrap(), 1);
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"r");
    assert_eq!(host.front_input(&other, b"s").unwrap(), 1);
    assert_eq!(host.dispatch_front(&other, &mut byte).unwrap(), 1);
    assert_eq!(byte, *b"s");
    host.finish_front(&other).unwrap();
    assert_eq!(host.end_front(&route, 702, &[]).unwrap().len(), 2);
    denied(host.front_output(&fresh, b"x"));
    let replacement = Publication {
        publication: 40,
        ..route.clone()
    };
    host.register_front(replacement.clone(), 4).unwrap();
    let (new, mut peer, _) = reserve(host, &replacement, 7);
    host.classify_front(&new, 12, &selection(7)).unwrap();
    host.admit_front(&new, &selection(7)).unwrap();
    host.end_front(&route, 702, &[]).unwrap();
    host.front_output(&new, b"y").unwrap();
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"y");
}

#[test]
fn draining_writer_and_lost_receipt_survive_restart_and_policy_commit() {
    let mut rig = laws::rig(&[]);
    rig.bind();
    let host = &mut rig.launcher;
    let route = route();
    host.handle(Request::RegisterFront(route.group(), route.publication, 10));
    select(host, &route, 8);
    let (old, mut peer, available) = reserve(host, &route, 8);
    let (waiting, _, _) = reserve(host, &route, 8);
    host.classify_front(&waiting, 84, &selection(8)).unwrap();
    host.classify_front(&old, 84, &selection(8)).unwrap();
    host.admit_front(&old, &selection(8)).unwrap();
    select(host, &route, 9);
    denied(host.admit_front(&waiting, &selection(8)));
    host.front_output(&old, b"d").unwrap();
    let mut byte = [0];
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"d");
    let (current, _, _) = reserve(host, &route, 9);
    denied(host.classify_front(&current, 84, &selection(8)));
    host.classify_front(&current, 84, &selection(9)).unwrap();
    denied(host.admit_front(&current, &selection(8)));
    host.admit_front(&current, &selection(9)).unwrap();
    available.store(false, Ordering::Release);
    let receipts = host.end_front(&route, 9, &[84]).unwrap();
    denied(host.front_output(&old, b"x"));
    denied(host.front_output(&current, b"x"));
    for r in &receipts {
        host.reconcile_front(r).unwrap();
    }
    let pending = host.front_policy_committed(&route, 9).unwrap();
    assert!(!pending.confirmed());
    assert_eq!(pending.pending.len(), 1);
    assert_eq!(pending.stopped().count(), 2);
    assert_eq!(pending.pending[0].generation, 8);
    assert_eq!(pending.pending[0].grant_instance, 84);
    let collect = Request::EndFront(route.group(), route.publication, 9, vec![84]);
    host.handle(collect.clone());
    let reports = host.take_events();
    assert!(
        reports.contains(&Event::Front(FrontEvent::FrontPolicyCommitted(
            route.group(),
            route.publication,
            9
        )))
    );
    for (exchange, generation, stopped) in
        [(&old, 8, false), (&waiting, 8, true), (&current, 9, true)]
    {
        assert_eq!(
            reports.contains(&Event::Front(FrontEvent::FrontWriterStopped(
                route.group(),
                route.publication,
                9,
                84,
                generation,
                exchange.1
            ))),
            stopped
        );
    }
    available.store(true, Ordering::Release);
    let mut drained = host.end_front(&route, 9, &[84]).unwrap();
    assert_eq!(drained.len(), 1);
    let lost = drained.pop().unwrap();
    assert_eq!(peer.read(&mut byte).unwrap(), 0);
    let (_dir, mut reopened) = restart(rig);
    assert_eq!(
        reopened.end_front(&route, 9, &[84]).unwrap(),
        [lost.clone()]
    );
    assert_eq!(
        reopened.front_status(&route, 9).unwrap().pending,
        pending.pending
    );
    assert!(!reopened.reconcile_front(&receipts[0]).unwrap().confirmed());
    let mut wrong = lost.clone();
    wrong.owner.generation = 9;
    denied(reopened.reconcile_front(&wrong));
    assert_eq!(
        reopened.front_status(&route, 9).unwrap().pending,
        pending.pending
    );
    reopened.handle(collect);
    assert!(
        reopened
            .take_events()
            .contains(&Event::Front(FrontEvent::FrontWriterStopped(
                route.group(),
                route.publication,
                9,
                84,
                8,
                old.1
            )))
    );
    assert!(reopened.reconcile_front(&lost).unwrap().confirmed());
    assert!(reopened.end_front(&route, 9, &[84]).unwrap().is_empty());
}

#[test]
fn withheld_owner_inventory_cannot_be_replaced_by_an_empty_process_table() {
    let mut rig = laws::rig(&[]);
    rig.bind();
    let route = route();
    rig.launcher.register_front(route.clone(), 1).unwrap();
    let (_, _peer, _) = reserve(&mut rig.launcher, &route, 1);
    let (stream, _other) = UnixStream::pair().unwrap();
    assert_eq!(
        rig.launcher
            .reserve_front(
                &route,
                next_serial(),
                1,
                Box::new(Sink {
                    stream,
                    available: Arc::new(AtomicBool::new(true)),
                    shared: false
                })
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    let (_dir, mut host) = restart(rig);
    assert_eq!(
        host.register_front(route.clone(), 1).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(host.end_front(&route, 11, &[]).unwrap().is_empty());
    let status = host.front_policy_committed(&route, 11).unwrap();
    assert!(!status.confirmed());
    assert_eq!(status.pending[0].grant_instance, 0);
    let mut changed = route.clone();
    changed.incarnation += 1;
    assert_eq!(
        host.front_status(&changed, 11).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    host.handle(Request::Bind(changed.group(), String::new(), String::new()));
    host.register_front(changed.clone(), 1).unwrap();
    select(&mut host, &changed, 1);
    let (new, mut peer, _) = reserve(&mut host, &changed, 1);
    host.classify_front(&new, 22, &selection(1)).unwrap();
    host.admit_front(&new, &selection(1)).unwrap();
    host.end_front(&route, 11, &[]).unwrap();
    host.front_output(&new, b"z").unwrap();
    let mut byte = [0];
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"z");
}

#[test]
fn wake_is_refused_at_dispatch_after_a_cut_and_recording_cannot_issue_it() {
    use crate::launcher::session::{Launch, Mode, Recording, tests::serve_fixture};
    let mut rig = laws::rig(&["exit 0"]);
    rig.bind();
    let route = route();
    let host = &mut rig.launcher;
    host.register_front(route.clone(), 4).unwrap();
    let (pending, _peer, _) = reserve(host, &route, 0);
    let mut launch = Launch {
        group: route.group(),
        assembly: vec![0; 32],
        args: vec![],
        mode: Mode::Serving(4, serve_fixture(0, None)),
        recording: Some(Recording {
            id: vec![4; 16],
            capture: None,
        }),
        generation: [0; 32],
        place: None,
        seat: None,
        memory: None,
        core_allowances: None,
        net_allowances: None,
    };
    denied(host.wake_front(&pending, 1, launch.clone()));
    launch.recording = None;
    let child = launch.child();
    for op in 1..=64 {
        assert!(matches!(
            host.supervisor
                .control
                .dispatch(op, Input::Pending(Signal::None, false)),
            Some(Effect::None)
        ));
    }
    host.wake_front(&pending, 1, launch.clone()).unwrap();
    assert!(host.supervisor.start_queue.contains_key(&child));
    let proofs = host.end_front(&route, 2, &[1]).unwrap();
    assert_eq!(proofs.len(), 1);
    assert_eq!(proofs[0].owner().grant_instance, 1);
    assert_eq!(proofs[0].owner().generation, 0);
    denied(host.wake_front(&pending, 1, launch));
    assert!(matches!(
        host.supervisor.control.dispatch(1, Input::SpawnFailed),
        Some(Effect::RefuseSpawn)
    ));
    let mut notices = Vec::new();
    host.supervisor.pump_start_queue(&host.poll, &mut notices);
    assert!(notices.iter().any(|n|matches!(n, ChildNotice::Event(Event::Refused(c,crate::launcher::session::Refusal::Spawn(s))) if *c==child && s=="Front wake withdrawn")));
    assert!(!host.supervisor.is_child_live(&child));
}

#[test]
fn corrupted_inventory_cannot_confirm_or_reopen_a_publication() {
    let mut rig = laws::rig(&[]);
    let route = route();
    rig.launcher.register_front(route.clone(), 4).unwrap();
    let (open, _peer, _) = reserve(&mut rig.launcher, &route, 3);
    rig.launcher.end_front(&route, 2, &[]).unwrap();
    let directory = rig.dir.path().join("state");
    let file = std::fs::read_dir(&directory)
        .unwrap()
        .map(Result::unwrap)
        .find(|e| e.file_name().to_string_lossy().starts_with("front-"))
        .unwrap();
    let mut bytes = std::fs::read(file.path()).unwrap();
    bytes[1] ^= 1;
    std::fs::write(file.path(), bytes).unwrap();
    assert_eq!(
        rig.launcher.front_status(&route, 2).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(
        rig.launcher.end_front(&route, 2, &[]).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    denied(rig.launcher.front_output(&open, b"x"));
}

#[test]
fn reattaching_the_same_generation_does_not_transfer_an_opening() {
    let mut rig = laws::rig(&[]);
    rig.bind();
    let host = &mut rig.launcher;
    let route = route();
    host.register_front(route.clone(), 4).unwrap();
    select(host, &route, 4);
    let (active, mut peer, _) = reserve(host, &route, 4);
    host.classify_front(&active, 17, &selection(4)).unwrap();
    host.admit_front(&active, &selection(4)).unwrap();
    let (pending, _, _) = reserve(host, &route, 4);
    host.classify_front(&pending, 17, &selection(4)).unwrap();
    host.supervisor
        .fronts
        .accepting
        .get_mut(&route.group())
        .unwrap()
        .transfer += 1;
    denied(host.admit_front(&pending, &selection(4)));
    denied(host.classify_front(&pending, 17, &selection(4)));
    host.front_output(&active, b"k").unwrap();
    let mut byte = [0];
    peer.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"k");
    let cuts = host.end_front(&route, 144, &[17]).unwrap();
    assert_eq!(cuts.len(), 3);
    denied(host.front_output(&active, b"q"));
}

#[test]
fn ingress_stop_waits_for_the_reserved_socket_and_serial() {
    let mut rig = laws::rig(&[]);
    let host = &mut rig.launcher;
    let mut route = route();
    route.birth = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
    host.handle(Request::RegisterFront(route.group(), route.publication, 4));
    host.handle(Request::CheckSite(
        7,
        format!("{}.example.test", route.birth),
        SiteCheck::Wire,
    ));
    assert!(
        host.take_events()
            .contains(&Event::Front(FrontEvent::SiteChecked(
                7,
                SiteStatus::Unavailable
            )))
    );
    let mut received = Vec::new();
    let mut opening = route.birth.as_bytes().to_vec();
    opening.extend_from_slice(b"head");
    host.supervisor
        .fronts
        .protected_notice(9, 300, 2, opening, &mut received);
    let [ChildNotice::Event(Event::Front(FrontEvent::FrontOpening(id, key, head)))] = &received[..]
    else {
        panic!("missing opening")
    };
    assert_eq!(key, &route.birth);
    assert_eq!(head, b"head");
    let id = *id;
    host.handle(Request::ReserveFront(
        id,
        route.group(),
        route.publication,
        17,
        0,
    ));
    assert!(
        host.take_events()
            .contains(&Event::Front(FrontEvent::FrontReserved(id)))
    );
    let cut = Request::EndFront(route.group(), route.publication, 91, vec![8]);
    host.handle(cut.clone());
    assert_eq!(host.front_status(&route, 91).unwrap().pending.len(), 1);
    received.clear();
    host.supervisor
        .fronts
        .protected_notice(10, 300, 1, vec![], &mut received);
    host.supervisor
        .fronts
        .protected_notice(10, 301, 2, vec![], &mut received);
    host.supervisor
        .fronts
        .protected_notice(11, 300, 2, b"late".to_vec(), &mut received);
    assert!(received.is_empty());
    host.handle(cut.clone());
    let stopped = Event::Front(FrontEvent::FrontWriterStopped(
        route.group(),
        route.publication,
        91,
        0,
        0,
        17,
    ));
    assert!(!host.take_events().contains(&stopped));
    host.supervisor
        .fronts
        .protected_notice(10, 300, 2, vec![], &mut received);
    assert!(
        matches!(&received[..], [ChildNotice::Event(Event::Front(FrontEvent::FrontReleased(n)))] if *n == id)
    );
    host.handle(cut.clone());
    assert!(host.take_events().contains(&stopped));
    assert!(!host.front_status(&route, 91).unwrap().confirmed());
    host.front_policy_committed(&route, 91).unwrap();
    host.handle(cut);
    assert!(
        host.take_events()
            .contains(&Event::Front(FrontEvent::FrontPolicyCommitted(
                route.group(),
                route.publication,
                91
            )))
    );
}

#[test]
fn policy_receipt_requires_the_selected_hub_and_the_exact_physical_cut() {
    use crate::launcher::session::{FrontPolicyCut, HostCommand, HubTicket, Wire};
    let mut rig = laws::rig(&[]);
    rig.bind();
    let host = &mut rig.launcher;
    let route = route();
    host.register_front(route.clone(), 4).unwrap();
    select(host, &route, 7);
    let hub = Child {
        group: route.group(),
        role: Role::Serving(7),
    };
    let (active, _peer, available) = reserve(host, &route, 7);
    host.classify_front(&active, 17, &selection(7)).unwrap();
    host.admit_front(&active, &selection(7)).unwrap();
    let mut cut = FrontPolicyCut {
        group: route.group(),
        publication: route.publication,
        operation: 44,
        instances: vec![17],
        generation: 7,
    };
    let ticket = HubTicket {
        session: [41; 16],
        sequence: 3,
    };
    let policy = HostCommand::FrontPolicy(ticket, 55, cut.clone());
    let delivery = HostCommand::FrontDelivery(3, ticket, 55, vec![1, 2, 3]);
    for (tag, command) in [(34u32, delivery), (35u32, policy)] {
        let wire = command.encode();
        assert_eq!(&wire[..4], &tag.to_le_bytes());
        assert_eq!(HostCommand::decode(&wire).unwrap(), command);
        assert!(HostCommand::decode(&wire[..wire.len() - 1]).is_err());
    }
    assert!(!host.front_policy_ready(&hub, &cut));
    available.store(false, Ordering::Release);
    host.collect_front_receipts(route.group(), route.publication, 44, &[17])
        .unwrap();
    assert!(!host.front_policy_ready(&hub, &cut));
    available.store(true, Ordering::Release);
    host.collect_front_receipts(route.group(), route.publication, 44, &[17])
        .unwrap();
    assert!(host.front_policy_ready(&hub, &cut));
    cut.instances = vec![19];
    host.accept_front_policy(&hub, &cut);
    assert!(!host.front_status(&route, 44).unwrap().policy_committed);
    cut.instances = vec![17];
    cut.generation = 8;
    host.accept_front_policy(&hub, &cut);
    assert!(!host.front_status(&route, 44).unwrap().policy_committed);
    cut.generation = 7;
    host.accept_front_policy(&hub, &cut);
    assert!(host.front_status(&route, 44).unwrap().confirmed());
    assert!(!host.front_policy_ready(&hub, &cut));
    assert!(
        host.take_events()
            .contains(&Event::Front(FrontEvent::FrontPolicyCommitted(
                route.group(),
                route.publication,
                44,
            )))
    );
}

#[test]
fn app_sequence_cannot_release_an_unrelated_front_connection() {
    use crate::launcher::session::{HostCommand, HostReply, HubTicket};
    let mut rig = laws::rig(&[]);
    let mut route = route();
    route.birth = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
    assert!(matches!(
        rig.ask(Request::Bind(
            route.group(),
            "127.0.0.1:0".into(),
            String::new()
        ))
        .as_slice(),
        [Event::Bound(..)]
    ));
    let host = &mut rig.launcher;
    host.register_front(route.clone(), 4).unwrap();
    select(host, &route, 7);
    let mut received = Vec::new();
    host.supervisor.fronts.protected_notice(
        9,
        300,
        2,
        route.birth.as_bytes().to_vec(),
        &mut received,
    );
    let [ChildNotice::Event(Event::Front(FrontEvent::FrontOpening(id, _, _)))] = &received[..]
    else {
        panic!("missing opening");
    };
    let id = *id;
    host.reserve_ingress(id, route.clone(), 17, 7);
    assert_eq!(
        host.take_events(),
        [Event::Front(FrontEvent::FrontReserved(id))]
    );
    let ticket = HubTicket {
        session: [9; 16],
        sequence: id,
    };
    let target = Child {
        group: laws::group(),
        role: Role::Serving(1),
    };
    let events = host.ask_request(Request::Command(
        target.clone(),
        HostCommand::AppDelivery(ticket, u64::MAX, vec![1]),
    ));
    host.classify_ingress(id, 17, selection(7));
    assert_eq!(
        host.take_events(),
        [Event::Front(FrontEvent::FrontClassified(id))]
    );
    assert_eq!(
        events,
        [Event::Placed(
            target,
            HostReply::CallAnswer(ticket, vec![5])
        )]
    );
    let front = HubTicket {
        sequence: id + 1,
        ..ticket
    };
    let holder = Child {
        group: route.group(),
        role: Role::Serving(7),
    };
    let events = host.ask_request(Request::Command(
        holder.clone(),
        HostCommand::FrontDelivery(id, front, u64::MAX, vec![2]),
    ));
    assert_eq!(
        events,
        [Event::Placed(holder, HostReply::CallAnswer(front, vec![4]))]
    );
}

#[test]
fn unknown_front_delivery_refuses_the_ticket() {
    use crate::launcher::session::{HostCommand, HostReply, HubTicket};
    let mut rig = laws::rig(&[]);
    let ticket = HubTicket {
        session: [9; 16],
        sequence: 1,
    };
    let target = Child {
        group: laws::group(),
        role: Role::Serving(1),
    };
    let events = rig.ask(Request::Command(
        target.clone(),
        HostCommand::FrontDelivery(1, ticket, u64::MAX, vec![1]),
    ));
    assert_eq!(
        events,
        [Event::Placed(
            target,
            HostReply::CallAnswer(ticket, vec![4])
        )]
    );
}
