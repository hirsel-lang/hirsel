use super::front::{Action, Legs, Owner, Publication, Side};
use super::{Order, Wire};
use crate::fd_message::{read_message, write_message};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;

fn send(legs: &mut Legs, owner: &Owner, action: Action, fd: &UnixStream, live: bool) {
    let (mut client, mut worker) = UnixStream::pair().unwrap();
    let bytes = Order::Front(owner.clone(), action).encode();
    write_message(&mut client, &bytes, &[fd.as_raw_fd()]).unwrap();
    let (frame, rights) = read_message(&mut worker).unwrap();
    let Order::Front(owner, action) = Order::decode(&frame).unwrap() else {
        panic!("expected scoped order")
    };
    legs.apply(owner, action, rights, live);
}

fn end(legs: &mut Legs, owner: &Owner, id: u64) -> Vec<u8> {
    let (mut result, ack) = UnixStream::pair().unwrap();
    send(legs, owner, Action::End(id), &ack, false);
    drop(ack);
    let mut bytes = Vec::new();
    result.read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn scoped_close_preserves_other_grants_and_births_in_the_same_worker() {
    let mut legs = Legs::default();
    let a = Owner {
        side: Side::Holder,
        route: Publication {
            birth: "grove".into(),
            incarnation: 3,
            publication: 4,
        },
        grant_instance: 24,
        generation: 1,
        owner: 2,
    };
    let b = Owner {
        grant_instance: 25,
        owner: 4,
        ..a.clone()
    };
    let c = Owner {
        route: Publication {
            birth: "delta".into(),
            ..a.route.clone()
        },
        ..a.clone()
    };
    let mut legs_io: Vec<_> = [&a, &b, &c]
        .into_iter()
        .map(|owner| {
            let (mut local, mut remote) = UnixStream::pair().unwrap();
            send(&mut legs, owner, Action::Hold, &local, true);
            local.write_all(b"a").unwrap();
            let mut bytes = [0];
            remote.read_exact(&mut bytes).unwrap();
            assert_eq!(bytes, *b"a");
            (local, remote)
        })
        .collect();
    for stale in [
        Owner {
            generation: 9,
            ..a.clone()
        },
        Owner {
            grant_instance: 25,
            ..a.clone()
        },
        Owner {
            route: Publication {
                publication: 7,
                ..a.route.clone()
            },
            ..a.clone()
        },
        Owner {
            route: Publication {
                incarnation: 4,
                ..a.route.clone()
            },
            ..a.clone()
        },
    ] {
        assert!(end(&mut legs, &stale, 90).is_empty());
    }
    legs_io[0].0.write_all(b"b").unwrap();
    let mut byte = [0];
    legs_io[0].1.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"b");
    let (lost, ack) = UnixStream::pair().unwrap();
    drop(lost);
    send(&mut legs, &a, Action::End(91), &ack, false);
    assert_eq!(legs_io[0].1.read(&mut byte).unwrap(), 0);
    assert!(legs_io[0].0.write(b"x").is_err());
    let receipt = end(&mut legs, &a, 91);
    let mut expected = 91u64.to_le_bytes().to_vec();
    expected.extend_from_slice(&5u32.to_le_bytes());
    expected.extend_from_slice(b"grove");
    for word in [3u64, 4, 24, 1, 2] {
        expected.extend_from_slice(&word.to_le_bytes());
    }
    expected.push(1);
    assert_eq!(receipt, expected);
    for (local, remote) in &mut legs_io[1..] {
        local.write_all(b"c").unwrap();
        remote.read_exact(&mut byte).unwrap();
        assert_eq!(byte, *b"c");
    }
    assert!(!end(&mut legs, &b, 92).is_empty());
    assert_eq!(legs_io[1].1.read(&mut byte).unwrap(), 0);
    assert_eq!(end(&mut legs, &a, 91), expected);
    legs_io[2].0.write_all(b"d").unwrap();
    legs_io[2].1.read_exact(&mut byte).unwrap();
    assert_eq!(byte, *b"d");
}
