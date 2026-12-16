use super::*;
use crate::launcher::session::{Group, Request, Writer, tests::serve_fixture};
use std::os::fd::AsFd;

fn launch(generation: u64) -> Launch {
    Launch {
        group: Group {
            name: "test".into(),
            incarnation: 7,
        },
        assembly: vec![5; 32],
        args: vec![],
        mode: Mode::Serving(generation, serve_fixture(0, None)),
        recording: None,
        generation: [0; 32],
        place: None,
        seat: None,
        memory: None,
        core_allowances: None,
        net_allowances: None,
    }
}

fn term(generation: u64) -> SupervisionEvidence {
    SupervisionEvidence {
        group: "test".into(),
        incarnation: 7,
        generation,
        domain: (4, 6),
        prior_retired: true,
    }
}

fn ready() -> PlaceReady {
    let mut read = Writer::default();
    read.u64(8);
    read.u64(9);
    read.bytes(&[10; 32]);
    read.u32(1);
    read.u64(1);
    read.bytes(&[]);
    read.bool(false);
    read.u32(0);
    PlaceReady {
        version: 1,
        store_hi: 8,
        store_lo: 9,
        release: vec![11; 32],
        read: read.0,
        ready_ns: 0,
        ingress_sockets: 0,
        describe: vec![],
    }
}

fn opening(nonce: [u8; 32]) -> ExecutionOpening {
    ExecutionOpening {
        term: term(1),
        store_id: (8, 9),
        branch: 0,
        version: 3,
        activation: 1,
        binding: [10; 32],
        release: [11; 32],
        executable: [5; 32],
        nonce,
    }
}

#[test]
fn custody_wire_is_exact() {
    assert_eq!(Event::ExecutionCustodyLost.encode(), [65, 0, 0, 0]);
    assert_eq!(
        Event::decode(&[65, 0, 0, 0]).unwrap(),
        Event::ExecutionCustodyLost
    );
    assert!(Event::decode(&[65, 0, 0, 0, 1]).is_err());
    let query = Request::CheckCustody(22, opening([23; 32]));
    let bytes = query.encode();
    assert_eq!(&bytes[..4], &54u32.to_le_bytes());
    assert_eq!(Request::decode(&bytes).unwrap(), query);
    for end in 0..bytes.len() {
        assert!(Request::decode(&bytes[..end]).is_err());
    }
    let mut wrong = bytes.clone();
    wrong.push(1);
    assert!(Request::decode(&wrong).is_err());
    let mut short = bytes;
    let offset = short.len() - 36;
    short[offset] = 31;
    assert!(Request::decode(&short).is_err());
    for (tag, command) in [
        (31u32, HostCommand::ExecutionReceipt(vec![3])),
        (32, HostCommand::ExecutionPin(vec![4])),
    ] {
        let wire = command.encode();
        assert_eq!(&wire[..4], &tag.to_le_bytes());
        assert_eq!(HostCommand::decode(&wire).unwrap(), command);
        assert!(HostCommand::decode(&wire[..8]).is_err());
    }
    let ask = HostReply::ExecutionAsk(vec![7]);
    assert_eq!(ask.encode(), [41, 0, 0, 0, 1, 0, 0, 0, 7]);
    assert_eq!(HostReply::decode(&ask.encode()).unwrap(), ask);
    for result in [None, Some(None), Some(Some((2, 4)))] {
        let answer = Event::CustodyChecked(13, result);
        assert_eq!(Event::decode(&answer.encode()).unwrap(), answer);
    }
    let invalid = Event::CustodyChecked(13, Some(Some((4, 2))));
    assert!(Event::decode(&invalid.encode()).is_err());
}

use ring::signature::{Ed25519KeyPair, KeyPair};

fn fleet(generation: u64) -> Launch {
    let mut launch = launch(generation);
    launch.place = Some((87, 3));
    launch.seat = Some((
        Seat {
            endpoint: "https://example.test".into(),
            region: "region".into(),
            bucket: "bucket".into(),
            prefix: "place/87/".into(),
        },
        "tenant".into(),
    ));
    launch
}

fn approve(
    c: &mut Custody,
    child: &Child,
    key: &Ed25519KeyPair,
) -> (ExecutionPin, ExecutionOpening) {
    let event = c.opened(child, &ready()).unwrap();
    assert_eq!(Event::decode(&event.encode()).unwrap(), event);
    let Event::ExecutionCustody(_, _, nonce, challenge, _) = event else {
        unreachable!()
    };
    let pin = ExecutionPin {
        namespace: vec![1],
        original: (8, 9),
        creation: [12; 32],
        all_inside: [13; 32],
        authority: key.public_key().as_ref().try_into().unwrap(),
        nonce,
    };
    assert_ne!(challenge, pin.creation);
    let mut current = opening(nonce);
    current.term = c.current(child).unwrap().term.clone();
    let command = HostCommand::ExecutionPin(pin.encode());
    assert!(!c.command(child, &command));
    c.accepting(child);
    let mut bad = pin.clone();
    bad.nonce[0] ^= 1;
    assert!(!c.command(child, &HostCommand::ExecutionPin(bad.encode())));
    assert!(c.command(child, &command));
    assert!(!c.command(child, &command));
    assert!(!c.reply(child, &ask(&pin, &current)));
    c.accepted(child);
    (pin, current)
}

fn ask(pin: &ExecutionPin, current: &ExecutionOpening) -> HostReply {
    let mut w = Writer::default();
    pin.policy(&mut w);
    current.put(&mut w);
    w.bytes(&[16; 32]);
    HostReply::ExecutionAsk(w.0)
}

fn receipt(
    key: &Ed25519KeyPair,
    pin: &ExecutionPin,
    current: &ExecutionOpening,
    earlier: Option<&ExecutionOpening>,
) -> HostCommand {
    let mut history = Writer::default();
    pin.policy(&mut history);
    current.put(&mut history);
    history.u32(u32::from(earlier.is_some()));
    if let Some(prior) = earlier {
        history.u64(prior.term.generation);
        history.u64(prior.version);
        history.bytes(&prior.nonce);
        history.u32(0);
        history.u32(1);
        history.u64(2);
        history.u64(3);
    } else {
        history.u32(0);
    }
    let mut reply = Writer::default();
    reply.bytes(&[16; 32]);
    reply.0.extend(&history.0);
    let mut message = b"hirsel.execution.receipt.v1\0".to_vec();
    message.extend([16; 32]);
    message.extend(Sha256::digest(
        [b"hirsel.execution.admission.v1\0".as_slice(), &history.0].concat(),
    ));
    reply.bytes(key.sign(&message).as_ref());
    HostCommand::ExecutionReceipt(reply.0)
}

#[test]
fn custody_binds_the_accepted_opening_and_consumes_the_nonce_once() {
    let dir = tempfile::tempfile().unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let mut c = Custody::default();
    let launch = fleet(1);
    let child = launch.child();
    c.reserve(&launch, [5; 32], Some(&term(1)), None);
    c.spawning(&child, dir.as_fd(), false);
    let (pin, current) = approve(&mut c, &child, &key);
    let changes: &[fn(&mut ExecutionOpening)] = &[
        |o| o.nonce[0] ^= 1,
        |o| o.term.domain.1 += 1,
        |o| o.term.group.push('x'),
        |o| o.term.incarnation += 1,
        |o| o.term.generation += 1,
        |o| o.term.prior_retired = false,
        |o| o.store_id.0 += 1,
        |o| o.branch = 1,
        |o| o.activation += 1,
        |o| o.binding[0] ^= 1,
        |o| o.release[0] ^= 1,
        |o| o.executable[0] ^= 1,
    ];
    let mut other = pin.clone();
    other.all_inside[0] ^= 1;
    assert!(!c.reply(&child, &ask(&other, &current)));
    for change in changes {
        let mut bad = current.clone();
        change(&mut bad);
        assert!(!c.reply(&child, &ask(&pin, &bad)));
    }
    assert!(c.current(&child).unwrap().check(&current).is_none());
    assert!(c.reply(&child, &ask(&pin, &current)));
    assert!(!c.reply(&child, &ask(&pin, &current)));
    let s = c.current(&child).unwrap();
    for change in changes {
        let mut bad = current.clone();
        change(&mut bad);
        assert!(s.check(&bad).is_none());
    }
    let mut later = current.clone();
    later.version += 1;
    assert!(s.check(&later).is_none());
    assert_eq!(s.check(&current), Some(None));
    assert_eq!(s.check(&current), None);
    let wrong = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
    assert!(!c.command(&child, &receipt(&wrong, &pin, &current, None)));
    let signed = receipt(&key, &pin, &current, None);
    assert!(c.command(&child, &signed));
    assert!(!c.command(&child, &signed));
    c.withdraw(&child);
    for g in 2..=4 {
        c.reserve(&fleet(g), [5; 32], Some(&term(g)), Some(g - 1));
    }
    let next = fleet(4).child();
    c.spawning(&next, dir.as_fd(), false);
    let (renewed, next_open) = approve(&mut c, &next, &key);
    assert_ne!(renewed.nonce, pin.nonce);
    assert!(!c.reply(&next, &ask(&pin, &current)));
    assert!(c.reply(&next, &ask(&renewed, &next_open)));
    assert_eq!(
        c.current(&next).unwrap().check(&next_open),
        Some(Some((2, 3)))
    );
    assert!(!c.command(&next, &receipt(&key, &renewed, &next_open, None)));
    assert!(c.command(&next, &receipt(&key, &renewed, &next_open, Some(&current))));
}

#[test]
fn custody_does_not_bridge_unverified_or_possibly_populated_reservations() {
    let dir = tempfile::tempfile().unwrap();
    let mut c = Custody::default();
    c.reserve(&fleet(3), [5; 32], Some(&term(3)), Some(2));
    assert!(c.current(&fleet(3).child()).is_none());
    c.reserve(&fleet(1), [5; 32], Some(&term(1)), None);
    c.reserve(&fleet(3), [5; 32], Some(&term(3)), Some(1));
    assert!(c.current(&fleet(3).child()).is_none());
    c.reserve(&fleet(1), [5; 32], Some(&term(1)), None);
    c.reserve(&fleet(2), [5; 32], Some(&term(2)), Some(1));
    c.spawning(&fleet(2).child(), dir.as_fd(), false);
    c.reserve(&fleet(3), [5; 32], Some(&term(3)), Some(2));
    assert!(c.current(&fleet(3).child()).is_none());
    c.reserve(&fleet(1), [5; 32], Some(&term(1)), None);
    let mut changed = fleet(2);
    changed.place = Some((87, 4));
    c.reserve(&changed, [5; 32], Some(&term(2)), Some(1));
    assert!(c.current(&changed.child()).is_none());
}

fn manifest(id: u64) -> Vec<u8> {
    let mut header = vec![0; 72];
    header[..8].copy_from_slice(&[1, 0, 1, 0, 56, 0, 0, 0]);
    header[16..24].copy_from_slice(b"HIRSTORE");
    header[24] = 25;
    header[28] = 1;
    header[32..40].copy_from_slice(&id.to_le_bytes());
    header[40] = 9;
    header[56] = 1;
    let checksum = hirsel_tape_format::xxh3(&[
        &id.to_le_bytes(),
        &9u64.to_le_bytes(),
        &[1],
        &1u64.to_le_bytes(),
        &[0; 8],
        &header[..8],
        &header[16..],
    ]);
    header[8..16].copy_from_slice(&checksum.to_le_bytes());
    header.extend([0; 16]);
    header
}

#[test]
fn custody_requires_a_new_directory_store_created_under_the_live_reservation() {
    use crate::launcher::group_dir::GroupDirs;
    for (preexisting, populated, id, opened) in [
        (true, false, 8, false),
        (false, true, 8, false),
        (false, false, 9, false),
        (false, false, 8, true),
    ] {
        let state = tempfile::tempdir().unwrap();
        let groups = GroupDirs::open(state.path()).unwrap();
        let mut c = Custody::default();
        let launch = launch(1);
        let child = launch.child();
        if preexisting {
            groups.create("test").unwrap();
        }
        c.reserve(&launch, [5; 32], Some(&term(1)), None);
        let (dir, created) = groups.create_store("test").unwrap();
        let path = groups.path("test").unwrap();
        if populated {
            std::fs::write(path.join("MANIFEST.a"), [1]).unwrap();
        }
        c.spawning(&child, dir.as_fd(), created);
        for slot in ["MANIFEST.a", "MANIFEST.b"] {
            std::fs::write(path.join(slot), manifest(id)).unwrap();
        }
        assert_eq!(c.opened(&child, &ready()).is_some(), opened);
    }
}

#[test]
fn custody_session_loss_invalidates_a_pending_check() {
    let dir = tempfile::tempfile().unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let mut c = Custody::default();
    let child = fleet(1).child();
    c.reserve(&fleet(1), [5; 32], Some(&term(1)), None);
    c.spawning(&child, dir.as_fd(), false);
    let (pin, current) = approve(&mut c, &child, &key);
    assert!(c.reply(&child, &ask(&pin, &current)));
    assert!(c.disconnect());
    assert!(!c.disconnect());
    assert!(c.current(&child).is_none());
    assert!(!c.command(&child, &receipt(&key, &pin, &current, None)));
}
