use super::{Answer, Completion, Instant, NonZeroU64, Outside, UnixStream, exchange, link};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

/// Answers reach their own callers in any order, and a cancelled call keeps its window
/// place until the peer answers it.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken exchange"
)]
pub fn check_numbered_exchanges() -> std::io::Result<()> {
    use exchange::{Exchange, Message, SourceWindow};
    use std::time::Duration;
    let (client, mut peer) = UnixStream::pair()?;
    let link = link::Link::start(client, SourceWindow::from_installed(2).unwrap())?;
    let far = Instant::now() + Duration::from_secs(60);
    let call = |arg: &[u8]| {
        let completion = Completion::new();
        let issue = link::Issue {
            message: Message::Issue {
                slot: 3,
                timeout_ms: 2500,
                target: exchange::Target::Hub,
                argument: arg,
            },
            end: far,
        };
        let waiter = link::Waiter {
            completion: completion.clone(),
            token: 0,
        };
        (completion, link.issue(issue, waiter))
    };
    let frame = |peer: &mut UnixStream| -> std::io::Result<(u8, u64, Vec<u8>)> {
        let mut word = [0; 8];
        peer.read_exact(&mut word)?;
        let mut body = vec![0; u64::from_le_bytes(word) as usize];
        peer.read_exact(&mut body)?;
        let Some(decoded) = Exchange::decode(&body) else {
            return Err(std::io::ErrorKind::InvalidData.into());
        };
        let argument = match decoded.message {
            Message::Issue { argument, .. } => argument.to_vec(),
            _ => Vec::new(),
        };
        Ok((body[0], decoded.id.get(), argument))
    };
    let answer = |peer: &mut UnixStream, id: u64, reply: &[u8]| {
        let id = NonZeroU64::new(id).unwrap();
        let frame = Exchange {
            id,
            message: Message::Answer(reply),
        };
        peer.write_all(&frame.encode().unwrap())
    };
    let wait = |completion: &Completion| -> Option<Answer> {
        for _ in 0..500 {
            if let Some(answer) = completion.0.lock().unwrap().1.take() {
                return Some(answer);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    };
    let (first, one) = call(b"a");
    let (second, two) = call(b"b");
    assert_eq!(
        call(b"c").1,
        Err(10),
        "a call past the window was not refused"
    );
    assert_eq!((one.unwrap().get(), two.unwrap().get()), (1, 2));
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 1, b"a".to_vec()));
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 2, b"b".to_vec()));
    answer(&mut peer, 2, b"\x00B")?;
    answer(&mut peer, 1, b"\x00A")?;
    assert_eq!(wait(&second), Some((0, b"B".to_vec())));
    assert_eq!(wait(&first), Some((0, b"A".to_vec())));

    let (abandoned, three) = call(b"d");
    let three = three.unwrap();
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 3, b"d".to_vec()));
    link.cancel(three);
    assert_eq!(frame(&mut peer)?, (exchange::CANCEL, 3, Vec::new()));
    let (fourth, four) = call(b"e");
    assert_eq!(four.unwrap().get(), 4);
    assert_eq!(
        call(b"f").1,
        Err(10),
        "a cancelled call left the window before its answer"
    );
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 4, b"e".to_vec()));
    answer(&mut peer, 3, b"\x00late")?;
    answer(&mut peer, 4, b"\x05")?;
    assert_eq!(wait(&fourth), Some((5, Vec::new())));
    assert_eq!(
        abandoned.0.lock().unwrap().1,
        None,
        "a cancelled caller heard its answer"
    );
    let (_, five) = call(b"g");
    assert_eq!(five.unwrap().get(), 5, "an answer freed no window place");
    Ok(())
}

/// Write `frame` with `fd` as `SCM_RIGHTS` on its first byte.
fn send_with_right(
    peer: &UnixStream,
    frame: &[u8],
    fd: std::os::fd::BorrowedFd<'_>,
) -> std::io::Result<()> {
    let n = crate::host::link_rights::send_with_right(peer, frame, fd)?;
    let mut peer = peer;
    peer.write_all(&frame[n..])
}

/// A link answer carries its socket exactly when it is Tier 1 and reaches its opener with
/// it; a descriptor on any other answer breaks the stream. Offers queue up to the window
/// with their carriers for one accept at a time, and an accept parked first is woken by
/// the next. Tier 0 ends meet once by token and Tier 1 ends carry frames both ways over
/// the passed socket; a dropped end reads `Gone` after what it sent.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken exchange"
)]
pub fn check_link_carriers() -> std::io::Result<()> {
    use super::carrier::{INLINE_LIMIT, Taken, meet, pump};
    use exchange::{Carrier, Exchange, LinkKind, LinkSource, Message, SourceWindow};
    use std::os::fd::AsFd;
    use std::time::Duration;
    super::wire::check_endpoints();
    let far = Instant::now() + Duration::from_secs(60);
    let wait = |completion: &Completion| -> Option<Answer> {
        for _ in 0..500 {
            if let Some(answer) = completion.0.lock().unwrap().1.take() {
                return Some(answer);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    };
    let waiter = |completion: &Arc<Completion>| link::Waiter {
        completion: completion.clone(),
        token: 0,
    };
    let birth = [b'c'; 41];
    // Parameter 3, no scope fields, no template, label 0.
    let tail = [&3u64.to_le_bytes()[..], &[0; 17]].concat();
    let open = |link: &link::Link| {
        let completion = Completion::new();
        let id = link.issue(
            link::Issue {
                message: Message::Link {
                    timeout_ms: exchange::MAX_TIMEOUT_MS,
                    birth: &birth,
                    base: b"ws://h/p",
                    tail: &tail,
                },
                end: far,
            },
            waiter(&completion),
        );
        (completion, id.unwrap().get())
    };
    let skip = |peer: &mut UnixStream| -> std::io::Result<u8> {
        let mut word = [0; 8];
        peer.read_exact(&mut word)?;
        let mut body = vec![0; u64::from_le_bytes(word) as usize];
        peer.read_exact(&mut body)?;
        Ok(body[0])
    };
    let encode = |id: u64, message: Message<'_>| {
        Exchange {
            id: NonZeroU64::new(id).unwrap(),
            message,
        }
        .encode()
        .unwrap()
    };

    // A Tier 1 answer hands its socket to the opener, which pumps frames over it.
    let (client, mut peer) = UnixStream::pair()?;
    let link = link::Link::start(client, SourceWindow::DEFAULT)?;
    let (opened, id) = open(&link);
    assert_eq!(skip(&mut peer)?, exchange::LINK);
    let (ours, mut theirs) = UnixStream::pair()?;
    let reply = [&[0, 2][..], &7u64.to_le_bytes()].concat();
    send_with_right(&peer, &encode(id, Message::Answer(&reply)), ours.as_fd())?;
    drop(ours);
    assert_eq!(wait(&opened), Some((0, reply[1..].to_vec())));
    let end = pump(opened.1.lock().unwrap().take().unwrap());
    end.outbound.push(b"ping".to_vec()).unwrap();
    let mut got = [0; 12];
    theirs.read_exact(&mut got)?;
    assert_eq!(got[..8], 4u64.to_le_bytes());
    assert_eq!(&got[8..], b"ping");
    theirs.write_all(&[&5u64.to_le_bytes()[..], b"hello"].concat())?;
    drop(theirs);
    let mut heard = Vec::new();
    while let Some(frame) = received(&end) {
        heard.push(frame);
    }
    assert_eq!(
        heard,
        [b"hello".to_vec()],
        "the peer's frame before its close"
    );
    assert_eq!(
        end.outbound.push(b"x".to_vec()),
        Err(3),
        "a send to a gone peer"
    );

    // Offers: an accept parked first is woken by the next offer, which carries its socket;
    // a Tier 0 offer carries none, and offers past the window are dropped.
    let accept =
        |link: &link::Link, completion: &Arc<Completion>| link.accept(|| waiter(completion));
    let first = Completion::new();
    assert!(matches!(accept(&link, &first), link::Accepted::Parked));
    assert!(matches!(
        accept(&link, &Completion::new()),
        link::Accepted::Busy
    ));
    let offer = |carrier| Message::Offer {
        kind: LinkKind::Wire,
        carrier,
        registration: 7,
        source: LinkSource::Child(&birth),
    };
    let (held, _) = UnixStream::pair()?;
    send_with_right(&peer, &encode(1, offer(Carrier::Tier1)), held.as_fd())?;
    assert_eq!(wait(&first), Some((0, Vec::new())));
    let window = SourceWindow::DEFAULT.get() as u64;
    let (sync, sync_id) = open(&link);
    assert_eq!(skip(&mut peer)?, exchange::LINK);
    for n in 2..=window + 2 {
        peer.write_all(&encode(n, offer(Carrier::Tier0([n as u8; 16]))))?;
    }
    // The reader is ordered: once this answer lands, every offer before it was read.
    peer.write_all(&encode(sync_id, Message::Answer(&[0, 0])))?;
    assert_eq!(wait(&sync), Some((0, vec![0])));
    let mut tokens = Vec::new();
    // The accept that finds the queue empty stays parked for the close below.
    let closing = loop {
        let completion = Completion::new();
        match accept(&link, &completion) {
            link::Accepted::Offer(link::Offered {
                carried: link::Carried::Socket(_),
                registration: 7,
                ..
            }) if tokens.is_empty() => tokens.push(0),
            link::Accepted::Offer(link::Offered {
                carried: link::Carried::Token(token),
                ..
            }) => tokens.push(token[0]),
            link::Accepted::Parked => break completion,
            _ => panic!("an offer lost its carrier"),
        }
    };
    let kept: Vec<u8> = std::iter::once(0).chain(2..=window as u8).collect();
    assert_eq!(tokens, kept, "the window, in offer order");
    // A descriptor on a call's answer breaks the stream, and a parked accept hears it.
    let (call, call_id) = {
        let completion = Completion::new();
        let id = link.issue(
            link::Issue {
                message: Message::Issue {
                    slot: 3,
                    timeout_ms: 2500,
                    target: exchange::Target::Hub,
                    argument: b"",
                },
                end: far,
            },
            waiter(&completion),
        );
        (completion, id.unwrap().get())
    };
    assert_eq!(skip(&mut peer)?, exchange::HUB);
    let (stray, _) = UnixStream::pair()?;
    send_with_right(
        &peer,
        &encode(call_id, Message::Answer(&[0])),
        stray.as_fd(),
    )?;
    assert_eq!(
        wait(&call),
        Some((24, Vec::new())),
        "a call answered with a descriptor"
    );
    assert!(
        wait(&closing).is_some(),
        "the parked accept slept through the close"
    );
    assert!(matches!(
        accept(&link, &Completion::new()),
        link::Accepted::Closed
    ));

    // Tier 0: the two sides meet once; a side claiming the token again gets a closed end.
    let token = *b"hirsel-link-chk!";
    let opener = meet(token, true);
    assert!(matches!(
        meet(token, true)
            .inbound
            .take(|| waiter(&Completion::new())),
        Taken::Closed
    ));
    let holder = meet(token, false);
    opener.outbound.push(b"to holder".to_vec()).unwrap();
    holder.outbound.push(b"to opener".to_vec()).unwrap();
    assert!(
        matches!(holder.inbound.take(|| waiter(&Completion::new())), Taken::Frame(f) if f == b"to holder")
    );
    assert!(
        matches!(opener.inbound.take(|| waiter(&Completion::new())), Taken::Frame(f) if f == b"to opener")
    );
    drop(holder);
    assert!(matches!(
        opener.inbound.take(|| waiter(&Completion::new())),
        Taken::Closed
    ));

    // Tier 1 records: inline through the limit, one sealed `memfd` above it, both ways.
    let (near, far_side) = UnixStream::pair()?;
    let (near, far_side) = (pump(near.into()), pump(far_side.into()));
    let small = vec![1; INLINE_LIMIT];
    let large: Vec<u8> = (0..3 * INLINE_LIMIT + 5).map(|at| at as u8).collect();
    near.outbound.push(small.clone()).unwrap();
    near.outbound.push(large.clone()).unwrap();
    far_side.outbound.push(large.clone()).unwrap();
    assert_eq!(received(&far_side), Some(small.clone()));
    assert_eq!(received(&far_side), Some(large.clone()));
    assert_eq!(received(&near), Some(large.clone()));
    check_sealed_records(&large)?;
    Ok(())
}

/// A frame above the inline limit goes as a header and one `memfd`, no inline bytes. A
/// peer's `memfd` that can still change, or a descriptor on an inline record, breaks the
/// link instead of delivering bytes its sender may rewrite. A host with no sealed `memfd`
/// carries every frame inline.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken exchange"
)]
fn check_sealed_records(large: &[u8]) -> std::io::Result<()> {
    use super::carrier::{SEALED, pump};
    use std::os::fd::AsFd;
    let Some(loose) = crate::host::link_rights::unsealed(large) else {
        return Ok(());
    };
    // On the wire the large frame is a header and one frozen `memfd`, no inline bytes.
    let (ours, theirs) = UnixStream::pair()?;
    let end = pump(ours.into());
    end.outbound.push(large.to_vec()).unwrap();
    let mut raw = link::Rights {
        stream: theirs,
        fds: Vec::new(),
    };
    let mut word = [0; 8];
    raw.read_exact(&mut word).unwrap();
    assert_eq!(u64::from_le_bytes(word), large.len() as u64 | SEALED);
    assert_eq!(raw.fds.len(), 1, "a sealed record without its memfd");
    for claimed in [true, false] {
        let (ours, theirs) = UnixStream::pair()?;
        let end = pump(ours.into());
        let header = if claimed {
            large.len() as u64 | SEALED
        } else {
            8
        };
        send_with_right(&theirs, &header.to_le_bytes(), loose.as_fd())?;
        if !claimed {
            (&theirs).write_all(&[0; 8])?;
        }
        assert_eq!(received(&end), None, "a forged record was delivered");
        assert_eq!(end.outbound.push(b"x".to_vec()), Err(3));
    }
    Ok(())
}

/// The next frame on `end`, waiting for it; None once the peer is gone.
fn received(end: &super::carrier::Endpoint) -> Option<Vec<u8>> {
    use super::carrier::Taken;
    loop {
        let completion = Completion::new();
        let parked = link::Waiter {
            completion: completion.clone(),
            token: 0,
        };
        match end.inbound.take(|| parked) {
            Taken::Frame(frame) => return Some(frame),
            Taken::Closed => return None,
            Taken::Busy => panic!("one receiver per end"),
            Taken::Parked => {
                for _ in 0..500 {
                    if completion.0.lock().unwrap().1.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
    }
}
