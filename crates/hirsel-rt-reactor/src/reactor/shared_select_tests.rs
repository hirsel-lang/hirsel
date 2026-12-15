use super::shared_tests::{Backend, Trace, on_each_backend, pair, pattern, tied_poll};
use super::*;
use std::{io::Write, net::TcpStream};

fn bounded(sockets: &mut Sockets, set: u32, name: u64) -> (u64, TcpStream) {
    let (socket, peer) = pair();
    let key = sockets.insert(socket.into()).unwrap();
    let (read, _write) = sockets.split(key);
    sockets.shared_add_bounded(set, read, name, false).unwrap();
    (read, peer)
}

fn hints(sockets: &Sockets, set: u32) -> Vec<u64> {
    let mut out = [0; 16];
    let total = sockets.shared_hints(set, &mut out).unwrap();
    out[..total].to_vec()
}

/// Poll until the set names exactly `want`, in order.
fn await_hints(sockets: &mut Sockets, set: u32, want: &[u64]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while hints(sockets, set) != want {
        assert!(
            std::time::Instant::now() < deadline,
            "hints {:?}, wanted {want:?}",
            hints(sockets, set)
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
        tied_poll(sockets);
    }
}

/// Members join queued: a FIFO take finds each dry and empties the queue.
fn settle(sockets: &mut Sockets, set: u32) {
    let mut probe = [0; 64];
    assert_eq!(sockets.shared_take(set, &mut probe), SharedTaken::Empty);
    assert_eq!(hints(sockets, set), [] as [u64; 0]);
}

fn hints_are_complete_distinct_and_nonconsuming(sockets: &mut Sockets, _: Backend) -> Trace {
    let set = sockets.shared_open();
    let (a, b, c) = (10, 20, 30);
    let mut peers: Vec<_> = [a, b, c]
        .into_iter()
        .map(|name| bounded(sockets, set, name).1)
        .collect();
    settle(sockets, set);
    for (index, peer) in peers.iter_mut().enumerate() {
        peer.write_all(&pattern(5, index as u8)).unwrap();
        await_hints(sockets, set, &[a, b, c][..=index]);
    }
    // More edges on a queued member name it once.
    peers[0].write_all(&pattern(5, 9)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    tied_poll(sockets);

    let mut exact = [0; 3];
    assert_eq!(sockets.shared_hints(set, &mut exact), Some(3));
    assert_eq!(exact, [a, b, c]);
    let mut short = [0; 2];
    let total = sockets.shared_hints(set, &mut short).unwrap();
    assert!(total > short.len(), "a truncated list must say so");
    assert_eq!((total, short), (3, [a, b]));
    let mut none = [0; 0];
    assert_eq!(sockets.shared_hints(set, &mut none), Some(3));

    let mut trace = Trace::default();
    let mut buffer = [0; 64];
    for _ in 0..3 {
        let piece = sockets.shared_take(set, &mut buffer);
        trace.take(piece, &buffer);
    }
    assert_eq!(trace.bytes(a), [pattern(5, 0), pattern(5, 9)].concat());
    assert_eq!(trace.bytes(b), pattern(5, 1));
    assert_eq!(trace.bytes(c), pattern(5, 2));
    trace
}

#[test]
fn hints_are_complete_distinct_and_nonconsuming_on_each_backend() {
    on_each_backend(
        ReactorPlan::DEFAULT,
        hints_are_complete_distinct_and_nonconsuming,
    );
}

fn a_selected_take_reads_only_its_member(sockets: &mut Sockets, _: Backend) -> Trace {
    let set = sockets.shared_open();
    let (a, b, c, d) = (1, 2, 3, 4);
    let mut members: Vec<_> = [a, b, c, d]
        .into_iter()
        .map(|name| bounded(sockets, set, name))
        .collect();
    settle(sockets, set);
    for (index, (_, peer)) in members.iter_mut().enumerate() {
        peer.write_all(&pattern(64, index as u8)).unwrap();
        await_hints(sockets, set, &[a, b, c, d][..=index]);
    }
    let mut trace = Trace::default();
    let mut buffer = [0; 16];
    let room = |_| usize::MAX;

    // A full read keeps C queued, behind its peers.
    let mut names = [0; 4];
    // Any allocation inside a guard section ends the process (debug builds).
    hirsel_guard::section(true);
    let total = sockets.shared_hints(set, &mut names);
    let piece = sockets.shared_take_selected(members[2].0, &mut buffer, room);
    hirsel_guard::section(false);
    assert_eq!((total, names), (Some(4), [a, b, c, d]));
    assert_eq!(piece, SharedTaken::Bytes { key: c, len: 16 });
    trace.take(piece, &buffer);
    assert_eq!(hints(sockets, set), [a, b, d, c]);

    // A paused member is never read, and no other member is read instead.
    sockets.shared_pause(members[1].0, true);
    assert_eq!(hints(sockets, set), [a, d, c]);
    let piece = sockets.shared_take_selected(members[1].0, &mut buffer, room);
    assert_eq!(piece, SharedTaken::Empty);
    assert_eq!(hints(sockets, set), [a, d, c]);

    // Credit bounds the selected read as it bounds a FIFO take.
    let piece = sockets.shared_take_selected(members[3].0, &mut buffer, |_| 5);
    assert_eq!(piece, SharedTaken::Bytes { key: d, len: 5 });
    trace.take(piece, &buffer);
    assert_eq!(hints(sockets, set), [a, c, d]);

    // A removed member is stale: selecting it reads nothing anywhere.
    let removed = members[0].0;
    sockets.shared_remove(removed);
    assert_eq!(hints(sockets, set), [c, d]);
    assert_eq!(
        sockets.shared_take_selected(removed, &mut buffer, room),
        SharedTaken::Empty
    );
    assert_eq!(hints(sockets, set), [c, d]);

    // Resuming appends; FIFO order continues from the selected state.
    sockets.shared_pause(members[1].0, false);
    assert_eq!(hints(sockets, set), [c, d, b]);
    let mut wide = [0; 256];
    loop {
        let piece = sockets.shared_take(set, &mut wide);
        if piece == SharedTaken::Empty {
            break;
        }
        trace.take(piece, &wide);
    }
    assert_eq!(trace.bytes(b), pattern(64, 1));
    assert_eq!(trace.bytes(c), pattern(64, 2));
    assert_eq!(trace.bytes(d), pattern(64, 3));
    assert_eq!(trace.bytes(a), [] as [u8; 0]);
    trace
}

#[test]
fn a_selected_take_reads_only_its_member_on_each_backend() {
    on_each_backend(ReactorPlan::DEFAULT, a_selected_take_reads_only_its_member);
}

fn a_selected_end_is_delivered_once(sockets: &mut Sockets, _: Backend) -> Trace {
    let set = sockets.shared_open();
    let (read, mut peer) = bounded(sockets, set, 7);
    settle(sockets, set);
    peer.write_all(b"tail").unwrap();
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    await_hints(sockets, set, &[7]);
    let mut trace = Trace::default();
    let mut buffer = [0; 64];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while trace.closed.is_empty() {
        assert!(std::time::Instant::now() < deadline, "{trace:?}");
        match sockets.shared_take_selected(read, &mut buffer, |_| usize::MAX) {
            SharedTaken::Empty => tied_poll(sockets),
            piece => trace.take(piece, &buffer),
        }
    }
    assert_eq!(trace.bytes(7), b"tail");
    assert_eq!(
        sockets.shared_take_selected(read, &mut buffer, |_| usize::MAX),
        SharedTaken::Empty
    );
    assert_eq!(hints(sockets, set), [] as [u64; 0]);
    trace
}

#[test]
fn a_selected_end_is_delivered_once_on_each_backend() {
    on_each_backend(ReactorPlan::DEFAULT, a_selected_end_is_delivered_once);
}

#[cfg(target_os = "linux")]
#[test]
fn hints_refuse_a_set_whose_ring_receive_runs_ahead() {
    let ring = match Uring::open_with(ReactorPlan::DEFAULT) {
        Ok(ring) => ring,
        Err(error) => {
            assert!(
                std::env::var_os("HIRSEL_TEST_REQUIRE_FILE_RING").is_none(),
                "this law needs a ring here: {error}"
            );
            eprintln!("skipped, the kernel offers no ring: {error}");
            return;
        }
    };
    let mut sockets = Sockets::default();
    sockets.poller = Some(Poller::from_uring(ring));
    let set = sockets.shared_open();
    let (socket, _peer) = pair();
    let key = sockets.insert(socket.into()).unwrap();
    let (read, _write) = sockets.split(key);
    sockets.shared_add(set, read, 1).unwrap();
    assert_eq!(sockets.shared_hints(set, &mut [0; 4]), None);
    sockets.shared_remove(read);
    assert_eq!(sockets.shared_hints(set, &mut [0; 4]), Some(0));
}

fn post_scope_reclamation_and_reuse_at_256_idle_members(
    sockets: &mut Sockets,
    _: Backend,
) -> Trace {
    const IDLE: usize = 256;
    let mut trace = Trace::default();
    let mut stale_key = 0u64;

    for round in 0..2u8 {
        let set = sockets.shared_open();
        let mut writes = Vec::with_capacity(IDLE + 1);
        let mut peers = Vec::with_capacity(IDLE + 1);
        let mut hot_read = 0u64;
        for i in 0..=IDLE {
            let (socket, peer) = pair();
            let key = sockets.insert(socket.into()).unwrap();
            let (read, write) = sockets.split(key);
            sockets
                .shared_add_bounded(set, read, (i as u64) + 1, false)
                .unwrap();
            if i == 0 {
                hot_read = read;
            }
            writes.push(write);
            peers.push(peer);
        }
        assert!(sockets.slots.capacity() >= IDLE + 1);
        settle(sockets, set);

        if round == 1 {
            // A stale key from the previous reclaimed scope must never alias a new slot.
            let mut probe = [0u8; 16];
            assert_eq!(
                sockets.shared_take_selected(stale_key, &mut probe, |_| usize::MAX),
                SharedTaken::Empty
            );
        }
        stale_key = hot_read;

        let msg = pattern(32, round + 1);
        peers[0].write_all(&msg).unwrap();
        await_hints(sockets, set, &[1]);

        let mut names = [0u64; 4];
        let mut buf = [0u8; 64];
        hirsel_guard::section(true);
        let total = sockets.shared_hints(set, &mut names);
        let piece = sockets.shared_take_selected(hot_read, &mut buf, |_| usize::MAX);
        hirsel_guard::section(false);
        assert_eq!(total, Some(1));
        assert_eq!(names[0], 1);
        assert_eq!(piece, SharedTaken::Bytes { key: 1, len: 32 });
        assert_eq!(&buf[..32], msg.as_slice());
        trace.take(piece, &buf);

        // Post-scope teardown: close the set and release every write half.
        sockets.shared_close(set);
        for write in writes {
            sockets.release(write);
        }
        drop(peers);

        assert!(sockets.is_empty());
        assert_eq!(sockets.slots.capacity(), 0);
        assert_eq!(sockets.free.capacity(), 0);
        #[cfg(target_os = "linux")]
        if let Some(poller) = sockets.poller.as_ref()
            && let super::Backend::Uring(ring) = &poller.backend
        {
            let (live, ids, retired, work, live_cap, ids_cap, retired_cap) =
                ring.watches().retained_state();
            // SAFETY: test owns the private ring.
            let head = unsafe { ring.ring.peek() }.map(|c| (c.user_data(), c.result(), c.flags()));
            assert_eq!(
                (live, ids, retired),
                (0, 0, 0),
                "round {round}: watches retained live={live} ids={ids} retired={retired} work={work} retried={} cq={} sq={} ring_sq={} ovf={} taskrun={} head={head:?}",
                ring.watches().retried,
                ring.ring.cq_len(),
                ring.pending_submissions(),
                ring.ring.sq_len(),
                ring.ring.overflowed(),
                ring.ring.taskrun(),
            );
            assert!(
                live_cap <= 64 && ids_cap <= 64 && retired_cap <= 64,
                "round {round}: watch capacities not shrunk: live={live_cap} ids={ids_cap} retired={retired_cap}"
            );
            assert!(
                ring.submissions_capacity() <= 64,
                "round {round}: submission queue not shrunk: {}",
                ring.submissions_capacity()
            );
        }
    }
    trace
}

#[test]
fn post_scope_reclamation_and_reuse_at_256_idle_members_on_each_backend() {
    on_each_backend(
        ReactorPlan::DEFAULT,
        post_scope_reclamation_and_reuse_at_256_idle_members,
    );
}
