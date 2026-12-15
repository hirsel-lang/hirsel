//! Ledger and socket-transit laws that need no scheduled interleaving.
use hirsel_rt_kernel::unit::ledger::conn::{Received, Sent};
use hirsel_rt_kernel::unit::ledger::{Took, UnitCtx};

/// A receive's lone-item take serves only its own inbox: with one item
/// published for inbox `a`, a take for inbox `b` leaves it on the port, and
/// `a`'s own take then gets it.
#[test]
fn lone_item_stays_with_its_inbox() {
    let mut u = UnitCtx::root_as(|| hirsel_rt_kernel::limit::Scheduler::root(4096), "U0");
    let (a, to_a) = u.conn_new(1, 8, 64).unwrap();
    let (b, to_b) = u.conn_new(1, 8, 64).unwrap();
    let mut v = u.alloc_block(16).unwrap();
    v.tag = 7;
    assert!(matches!(u.send(&to_a, v, false), Sent::Accepted));
    assert!(!u.take_single_item(&b.0), "b took a's item");
    assert!(u.port.pending(), "a refused take moved the item");
    assert!(unsafe { b.0.owner_side() }.taken.is_empty());
    assert!(u.take_single_item(&a.0));
    match u.receive(&a) {
        Received::Ok(v) => {
            assert_eq!(v.tag, 7);
            assert!(u.drop_value(v).is_none());
        }
        other => panic!("a's receive: {other:?}"),
    }
    u.drop_client(to_a);
    u.drop_client(to_b);
    for inbox in [&a, &b] {
        u.seal(inbox);
        while u.wait().0 != Took::SealAnswer {}
        let (causes, took) = u.clean(inbox);
        assert!(causes.is_empty());
        if !took.iter().any(|t| t.0 == Took::LastRelease) {
            while u.wait().0 != Took::LastRelease {}
        }
    }
    assert_eq!(u.current_used(), 0, "the root kept a charge");
}

#[cfg(feature = "record")]
#[test]
fn replay_takes_preseal_items_before_the_single_seal_answer() {
    use hirsel_rt_kernel::unit::{ledger::Body, packing::CrossSend};

    let mut u = UnitCtx::root(|| hirsel_rt_kernel::limit::Scheduler::root(4096));
    let (inbox, client) = u.conn_new_cross(1, 8, 0, 1, &[]).unwrap();
    let replay = |u: &mut UnitCtx, byte: u8| {
        // SAFETY: the item is one flat byte, pinned until replay copies it.
        unsafe { u.replay_item(&inbox.0, CrossSend::new(&byte), 0) }
    };
    u.park();
    u.seal(&inbox);
    for byte in [7, 11] {
        assert!(replay(&mut u, byte));
        assert_eq!(u.take().unwrap().0, Took::Item);
        assert!(!replay(&mut u, 99), "full slot admitted another item");
        assert!(u.take().is_none());
        let received = inbox.0.receive_cross(|_, flat, _, _| {
            // SAFETY: this slot holds the one initialized byte above.
            assert_eq!(unsafe { *flat }, byte);
            Ok::<_, ()>(())
        });
        assert_eq!(received, Some(Ok(())));
    }
    assert!(u.admit_parked(|b| matches!(b, Body::SealAnswer(_))));
    assert_eq!(u.take().unwrap().0, Took::SealAnswer);
    assert!(!replay(&mut u, 13), "an item arrived after the answer");
    assert!(u.take().is_none());
    assert!(!u.reach_oldest(), "an extra answer was published");
    u.drop_client(client);
    let (causes, took) = u.clean(&inbox);
    assert!(causes.is_empty() && took.is_empty());
    assert!(u.admit_parked(|b| matches!(b, Body::LastRelease(..))));
    assert_eq!(u.take().unwrap().0, Took::LastRelease);
    assert_eq!(u.current_used(), 0);
}

/// An edge queued before the send belongs to the receiving registration.
#[test]
fn socket_crosses_pending_readiness() {
    use hirsel_rt_reactor::Sockets;
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;
    use std::os::unix::net::UnixStream;

    let (socket, mut peer) = UnixStream::pair().unwrap();
    socket.set_nonblocking(true).unwrap();
    let mut sender = Sockets::default();
    let key = sender.insert(socket.into()).unwrap();
    let stale = sender.arm(key, false, 1).unwrap();
    sender.disarm(key, false);
    let source = sender.poller().unwrap();
    sender.dispatch_polled(source.poll(Some(0)).unwrap().unwrap(), |_| unreachable!());
    peer.write_all(b"x").unwrap();

    let moving = sender.detach(key).unwrap();
    // epoll's removal drops the queued edge; an io_uring batch may still
    // carry it from the retired watch (net.md, Watch identity). Either way
    // it must not ready the socket that reuses the slot.
    let old = source.poll(Some(0)).unwrap().unwrap();

    let (replacement, _peer) = UnixStream::pair().unwrap();
    let replacement = sender.insert(replacement.into()).unwrap();
    sender.arm(replacement, false, 2).unwrap();
    sender.dispatch_polled(old, |_| panic!("a retired watch's edge reached the sender"));
    sender.dispatch(stale, hirsel_rt_reactor::ready::Ready::READABLE, |_| {
        panic!("stale readiness reached the sender")
    });

    let mut receiver = Sockets::default();
    let key = receiver.attach(moving).unwrap();
    receiver.arm(key, false, 3).unwrap();
    let mut ready = Vec::new();
    receiver.poll(Some(0), |token| ready.push(token)).unwrap();
    assert_eq!(ready, [3]);
    // SAFETY: dup creates a new descriptor, which the test alone owns.
    let fd = unsafe { libc::dup(receiver.fd(key)) };
    assert!(fd >= 0);
    let mut socket = unsafe { UnixStream::from_raw_fd(fd) };
    let mut data = [0];
    socket.read_exact(&mut data).unwrap();
    assert_eq!(data, *b"x");
}
