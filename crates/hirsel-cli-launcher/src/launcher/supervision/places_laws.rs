use super::request_param;

fn frame(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn only_attributed_hub_grant_checks_reach_the_catalog() {
    use super::{Child, ChildNotice, Conn, Event, PlacesStream};
    use crate::launcher::ready::Readiness;
    use crate::launcher::session::{Group, Role};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    let child = Child {
        group: Group {
            name: "hub".into(),
            incarnation: 7,
        },
        role: Role::Serving(23),
    };
    let poll = Readiness::new().unwrap();
    let (mut client, server) = UnixStream::pair().unwrap();
    client.set_nonblocking(true).unwrap();
    let mut relay = PlacesStream::new(
        Conn::new(&poll, server).unwrap(),
        hirsel_launch::PlacesService {
            called: Vec::new(),
            params: vec![(3, "books".into())],
            seed: false,
        },
    );
    let mut events = Vec::new();
    let slot = 3u64.to_le_bytes();
    let missing = 4u64.to_le_bytes();
    let word = 0u64.to_le_bytes();
    let bytes = 1u64.to_le_bytes();
    let tag_size = 5u64.to_le_bytes();
    let raw = frame(&[
        &[8],
        &bytes,
        b"d",
        &word,
        &bytes,
        b"s",
        &[0],
        &slot,
        &word,
        &word,
    ]);
    let grant = |param: &[u8]| frame(&[&[128], &tag_size, b"books", &word, param, &word, &word]);
    let begin = |param: &[u8]| frame(&[&[129], &tag_size, b"birth", &word, param, &word, &word]);
    for refused in [
        frame(&[&[4], &word, &word]),
        raw,
        grant(&missing),
        begin(&missing),
    ] {
        client
            .write_all(&(refused.len() as u64).to_le_bytes())
            .unwrap();
        client.write_all(&refused).unwrap();
        relay.read(&child, &mut events);
        let mut answer = [0; 9];
        client.read_exact(&mut answer).unwrap();
        assert_eq!(answer, [1, 0, 0, 0, 0, 0, 0, 0, 4]);
        assert!(events.is_empty());
    }
    for (i, approved) in [grant(&slot), begin(&slot)].into_iter().enumerate() {
        client
            .write_all(&(approved.len() as u64).to_le_bytes())
            .unwrap();
        client.write_all(&approved).unwrap();
        relay.read(&child, &mut events);
        let number = 4 + i as u64;
        assert!(
            matches!(events.as_slice(), [ChildNotice::Event(Event::PlacesAsked(c, n, name, actual))]
            if c == &child && *n == number && name == "books" && actual == &approved)
        );
        events.clear();
        relay.answered(&child, number, &[10], &mut events);
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The shared wire fixture's frame of this kind.
fn fixture(kind: &str) -> Vec<u8> {
    let table = include_str!("../../../../hirsel-core-ids/testdata/places-exchanges.tsv");
    table
        .lines()
        .find_map(|line| line.strip_prefix(kind)?.strip_prefix('\t'))
        .map(hex)
        .unwrap()
}

/// Numbered calls: only a serving child's call on a to-Hub slot reaches the host, with
/// the cutoff its timeout set; at most the window is in flight, a cancelled call keeps
/// its place until the host answers, and each answer reaches the child under its own id.
#[test]
fn numbered_calls_reach_the_host_within_the_window_and_answer_by_id() {
    use super::{ChildNotice, Conn, Event, PlacesStream};
    use crate::launcher::ready::Readiness;
    use crate::launcher::session::{Child, Group, Role};
    use hirsel_core_ids::launch::exchange::{Exchange, Message, SourceWindow, Target};
    use std::{
        io::{Read, Write},
        num::NonZeroU64,
        os::unix::net::UnixStream,
    };
    let child = Child {
        group: Group {
            name: format!("c{}", "a".repeat(40)),
            incarnation: 7,
        },
        role: Role::Serving(23),
    };
    let poll = Readiness::new().unwrap();
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut relay = PlacesStream::new(
        Conn::new(&poll, server).unwrap(),
        hirsel_launch::PlacesService {
            params: Vec::new(),
            called: vec![
                hirsel_launch::CalledSlot {
                    position: 3,
                    name: "sessions".into(),
                    source: hirsel_launch::CallSource::ClassChild,
                },
                hirsel_launch::CalledSlot {
                    position: 4,
                    name: "owned".into(),
                    source: hirsel_launch::CallSource::OwningHub {
                        manager: "runs".into(),
                    },
                },
            ],
            seed: false,
        },
    );
    let id = |n: u64| NonZeroU64::new(n).unwrap();
    let birth = [b'c'; 41];
    let issue = |n: u64, slot: u64, target: Target<'_>, argument: &[u8]| {
        Exchange {
            id: id(n),
            message: Message::Issue {
                slot,
                timeout_ms: 2500,
                target,
                argument,
            },
        }
        .encode()
        .unwrap()
    };
    let answer = |n: u64, reply: &[u8]| {
        Exchange {
            id: id(n),
            message: Message::Answer(reply),
        }
        .encode()
        .unwrap()
    };
    let heard = |client: &mut UnixStream| {
        let mut size = [0; 8];
        client.read_exact(&mut size).unwrap();
        let mut body = vec![0; u64::from_le_bytes(size) as usize];
        client.read_exact(&mut body).unwrap();
        [&size[..], &body].concat()
    };
    let mut notices = Vec::new();
    let mut malformed = issue(5, 3, Target::Hub, b"\x34\x12");
    malformed[0] += 1;
    malformed.push(0);
    for (role, frame, status) in [
        (child.role, issue(1, 4, Target::Hub, b""), 4),
        (Role::Install(23), issue(2, 3, Target::Hub, b""), 4),
        (
            child.role,
            issue(
                4,
                3,
                Target::Child {
                    wake: false,
                    birth: &birth,
                },
                b"",
            ),
            4,
        ),
        (child.role, malformed, 22),
    ] {
        client.write_all(&frame).unwrap();
        relay.read(
            &Child {
                role,
                ..child.clone()
            },
            &mut notices,
        );
        assert_eq!(
            heard(&mut client),
            answer(
                u64::from_le_bytes(frame[9..17].try_into().unwrap()),
                &[status]
            )
        );
        assert!(notices.is_empty());
    }
    // An owning Hub's call on its FromHub slot reaches the host with its start mode and
    // birth after the cutoff, and is answered under its own id.
    let start = hirsel_rt_kernel::tasks::clock::monotonic_ns();
    client
        .write_all(&issue(
            6,
            4,
            Target::Child {
                wake: true,
                birth: &birth,
            },
            b"\x34\x12",
        ))
        .unwrap();
    relay.read(&child, &mut notices);
    let [ChildNotice::Event(Event::PlacesAsked(c, n, name, packet))] = &notices[..] else {
        panic!("the owning Hub's call reaches the host")
    };
    assert_eq!((c, name.as_str()), (&child, "owned"));
    let end = u64::from_le_bytes(packet[9..17].try_into().unwrap());
    assert!(
        (start..=hirsel_rt_kernel::tasks::clock::monotonic_ns()).contains(&(end - 2_500_000_000))
    );
    assert_eq!(
        packet,
        &[
            &[0x0a][..],
            &4u64.to_le_bytes(),
            &end.to_le_bytes(),
            &[1],
            &birth,
            &2u64.to_le_bytes(),
            b"\x34\x12",
        ]
        .concat()
    );
    let n = *n;
    notices.clear();
    relay.answered(&child, n, &[5], &mut notices);
    assert_eq!(heard(&mut client), answer(6, &[5]));
    // The fixture's call: id 0x0102030405060708 on slot 3 with a 2500 ms timeout.
    let first = 0x0102_0304_0506_0708;
    let start = hirsel_rt_kernel::tasks::clock::monotonic_ns();
    client.write_all(&fixture("Hub")).unwrap();
    let window = u64::from(SourceWindow::DEFAULT.get());
    for k in 1..=window {
        client
            .write_all(&issue(first + k, 3, Target::Hub, &[k as u8]))
            .unwrap();
    }
    relay.read(&child, &mut notices);
    let asked: Vec<u64> = notices
        .iter()
        .map(|notice| match notice {
            ChildNotice::Event(Event::PlacesAsked(c, n, name, packet)) => {
                assert_eq!((c, name.as_str()), (&child, "sessions"));
                assert_eq!(packet[..9], [&[9][..], &3u64.to_le_bytes()].concat());
                *n
            }
            _ => panic!("only calls reach the host"),
        })
        .collect();
    assert_eq!(asked.len() as u64, window);
    let ChildNotice::Event(Event::PlacesAsked(_, _, _, packet)) = &notices[0] else {
        unreachable!()
    };
    let end = u64::from_le_bytes(packet[9..17].try_into().unwrap());
    assert!(
        (start..=hirsel_rt_kernel::tasks::clock::monotonic_ns()).contains(&(end - 2_500_000_000))
    );
    assert_eq!(
        &packet[17..],
        &[&2u64.to_le_bytes()[..], b"\x34\x12"].concat()
    );
    assert_eq!(heard(&mut client), answer(first + window, &[10]));
    notices.clear();
    // Cancelling the fixture's call reaches the host; the call still holds its place.
    client.write_all(&fixture("Cancel")).unwrap();
    client
        .write_all(&issue(first + window + 1, 3, Target::Hub, b""))
        .unwrap();
    relay.read(&child, &mut notices);
    assert!(
        matches!(&notices[..], [ChildNotice::Event(Event::PlacesCancelled(c, n))]
        if c == &child && *n == asked[0])
    );
    assert_eq!(heard(&mut client), answer(first + window + 1, &[10]));
    notices.clear();
    // Answers arrive in the host's order, each under the call's own id.
    relay.answered(&child, asked[0], b"\x00\x34\x12", &mut notices);
    assert_eq!(heard(&mut client), fixture("Answer"));
    relay.answered(&child, asked[3], &[0, 3], &mut notices);
    relay.answered(&child, asked[2], &[0, 2], &mut notices);
    assert_eq!(heard(&mut client), answer(first + 3, &[0, 3]));
    assert_eq!(heard(&mut client), answer(first + 2, &[0, 2]));
    // A new host session answers what the old one had in doubt; its late answers drop.
    relay.abandon();
    for k in [1, 4, 5, 6, 7] {
        assert_eq!(heard(&mut client), answer(first + k, &[24]));
    }
    let fresh = first + window + 2;
    client
        .write_all(&issue(fresh, 3, Target::Hub, b""))
        .unwrap();
    relay.read(&child, &mut notices);
    let [ChildNotice::Event(Event::PlacesAsked(_, again, _, _))] = &notices[..] else {
        panic!("missing replacement call")
    };
    let again = *again;
    relay.answered(&child, asked[1], &[0, 1], &mut Vec::new());
    relay.answered(&child, again, &[0, 9], &mut Vec::new());
    assert_eq!(heard(&mut client), answer(fresh, &[0, 9]));
    // An id issued before closes the stream.
    notices.clear();
    client
        .write_all(&issue(fresh, 3, Target::Hub, b""))
        .unwrap();
    relay.read(&child, &mut notices);
    assert!(notices.is_empty());
    assert_eq!(client.read(&mut [0]).unwrap(), 0);
}

/// The launcher finds the position where the client's encoder put it, after a request
/// of each kind, and refuses a frame cut inside a field.
#[test]
fn request_param_follows_each_request_kind() {
    let one = 1u64.to_le_bytes();
    let two = 2u64.to_le_bytes();
    let five = 5u64.to_le_bytes();
    let ensure = frame(&[&[1], &one, b"k", &two, b"sd", &five, &0u64.to_le_bytes()]);
    assert_eq!(request_param(&ensure), Some(Some(5)));
    let list = frame(&[&[3], &[1], &one, b"a", &two, &five]);
    assert_eq!(request_param(&list), Some(Some(5)));
    let retire_none = frame(&[&[7], &one, b"k", &[0], &five]);
    assert_eq!(request_param(&retire_none), Some(Some(5)));
    let retire_some = frame(&[&[7], &one, b"k", &[1], &two, b"id", &five]);
    assert_eq!(request_param(&retire_some), Some(Some(5)));
    assert_eq!(request_param(&[4]), Some(None));
    assert_eq!(request_param(&ensure[..10]), None);
}
