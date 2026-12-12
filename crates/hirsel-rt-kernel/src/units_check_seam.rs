//! The checker's seam: the pool's atomics, locks, thread parks, clock and
//! epoll/eventfd calls as scheduling points (see `units_check.rs`).
use super::{Wait, lock, me, note, point, quiet, t0};
use std::panic::Location;
use std::sync::atomic::Ordering;

fn at_point(addr: usize, op: &'static str, at: &'static Location<'static>) {
    if let Some(m) = me() {
        let q = quiet(addr);
        super::LAST_QUIET.set(q);
        if !q {
            point(m, Wait::Run, |st| format!("{op} {}", st.name(addr)), at);
        }
    }
}

pub(super) fn observe_atomics() {
    use crate::unit::checked_lock::{self, LockHooks};
    crate::unit::atomics::observe(at_point, |text| note(text), shown, super::unit_name);
    checked_lock::observe(LockHooks {
        begin: |address, at| {
            let worker = me()?;
            if !quiet(address) {
                point(
                    worker,
                    Wait::Run,
                    |st| format!("lock {}", st.name(address)),
                    at,
                );
            }
            Some(worker)
        },
        held: |worker, address, at| {
            point(
                worker,
                Wait::Lock(address),
                |st| format!("lock {} (held: waits)", st.name(address)),
                at,
            );
        },
        released: |address| {
            if SCHED_ON.load(Ordering::Relaxed) {
                let mut st = lock();
                for t in &mut st.threads {
                    if t.wait == Wait::Lock(address) {
                        t.wait = Wait::Run;
                    }
                }
            }
        },
    });
}

pub(super) static SCHED_ON: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[track_caller]
pub(crate) fn monotonic_ns() -> u64 {
    if SCHED.get().is_none() {
        return crate::tasks::clock::monotonic_ns();
    }
    if let Some(m) = me() {
        point(m, Wait::Run, |_| "clock".into(), Location::caller());
    }
    lock().time
}
use super::SCHED;

/// The pool's wait on a slot's readiness set (`Handle::wait`): passes
/// through outside a checker run, and is the modelled epoll_wait inside one.
#[track_caller]
pub(crate) fn wait(
    handle: hirsel_rt_reactor::ready::Handle,
    evs: &mut [hirsel_rt_reactor::ready::Event],
    timeout_ns: Option<u64>,
) -> usize {
    let at = Location::caller();
    let Some(m) = me() else {
        return handle.wait(evs, timeout_ns).unwrap_or(0);
    };
    let max = evs.len();
    point(
        m,
        Wait::Run,
        |_| match timeout_ns {
            None => "epoll_wait timeout none".into(),
            Some(ns) => format!("epoll_wait timeout {ns}ns"),
        },
        at,
    );
    let mut deadline = None;
    let k = lock()
        .kernel
        .slots
        .iter()
        .position(|s| s.handle == handle)
        .expect("epoll_wait on an unmodelled descriptor");
    loop {
        let mut st = lock();
        let mut n = 0usize;
        let mut got = Vec::new();
        if std::mem::take(&mut st.kernel.slots[k].wake) && n < max {
            evs[n] = hirsel_rt_reactor::ready::Event::new(
                super::super::WAKE_TAG,
                hirsel_rt_reactor::ready::Ready::READABLE,
            );
            n += 1;
            got.push("wake eventfd".to_string());
        }
        while n < max
            && let Some((tag, ev)) = st.kernel.slots[k].edges.pop_front()
        {
            evs[n] = hirsel_rt_reactor::ready::Event::new(tag, ev);
            n += 1;
            got.push(format!(
                "edge unit {} key {}",
                tag >> hirsel_rt_reactor::SHARED_UNIT_SHIFT,
                tag & 0xffff_ffff
            ));
        }
        if n > 0 {
            st.log(m, format!("epoll_wait returns {n}: {}", got.join(", ")));
            return n;
        }
        if timeout_ns == Some(0) {
            st.log(m, "epoll_wait returns 0".into());
            return 0;
        }
        if deadline.is_none()
            && let Some(ns) = timeout_ns
        {
            deadline = Some(st.time.saturating_add(ns));
        }
        if let Some(d) = deadline
            && st.time >= d
        {
            st.log(m, "epoll_wait times out".into());
            return 0;
        }
        drop(st);
        point(
            m,
            Wait::Epoll(k, deadline),
            |_| {
                format!(
                    "epoll_wait blocks (deadline {:?})",
                    deadline.map(|d| (d - super::t0()) / 1000)
                )
            },
            at,
        );
    }
}
/// A slot's wake (`Waker::wake`): passes through outside a checker run,
/// and is the modelled eventfd write inside one.
#[track_caller]
pub(crate) fn wake(waker: hirsel_rt_reactor::ready::Waker) {
    let at = Location::caller();
    let Some(m) = me() else {
        return waker.wake();
    };
    point(m, Wait::Run, |_| "write wake eventfd".into(), at);
    let mut st = lock();
    let k = st
        .kernel
        .slots
        .iter()
        .position(|s| s.waker == waker)
        .expect("write on an unmodelled descriptor");
    st.kernel.wake_writes += 1;
    st.kernel.slots[k].wake = true;
    st.wake_epoll(k);
}

/// An integer as the trace shows it: a value near modelled time as an
/// instant since the start, so traces do not depend on the real clock.
pub(super) fn shown(v: u64) -> String {
    let t = t0();
    if v == u64::MAX {
        "MAX".into()
    } else if v > t.saturating_sub(20_000_000_000) && v < t + 1_000_000_000_000 {
        format!("t{}", rel(v))
    } else {
        v.to_string()
    }
}
/// A modelled instant as microseconds since the start, or "none".
pub(super) fn rel(t: u64) -> String {
    if t == u64::MAX {
        "none".into()
    } else {
        format!("{:.3}us", t.saturating_sub(t0()) as f64 / 1000.0)
    }
}

/// A blocking host call that never returns (a write to a stalled pipe).
pub(super) fn host_block() -> ! {
    let m = me().unwrap();
    point(
        m,
        Wait::Host,
        |_| "blocks in a host write that never returns".into(),
        Location::caller(),
    );
    unreachable!()
}

pub(super) fn name_pool(st: &mut super::State, p: &super::super::Pool, w: usize, units: u32) {
    fn addr<T>(x: &T) -> usize {
        x as *const T as usize
    }
    let mut n = |addr: usize, s: String| {
        st.names.insert(addr, s);
    };
    n(addr(p.work.checked_count()), "queued".into());
    n(addr(&p.searching), "searching".into());
    n(addr(&p.nsleep), "nsleep".into());
    n(addr(&super::super::LIVE), "live".into());
    n(addr(&p.stop), "stop".into());
    n(addr(p.work.injector()), "injector".into());
    n(addr(&p.idle), "idle list".into());
    for ix in 0..w {
        n(addr(p.work.lifo(ix)), format!("private slot {ix}"));
        n(addr(p.work.lifo_at(ix)), format!("lifo_at {ix}"));
        n(addr(p.work.lifo_runs(ix)), format!("lifo_runs {ix}"));
        n(addr(p.work.local(ix)), format!("local queue {ix}"));
        n(
            addr(p.work.checked_local_queued(ix)),
            format!("local_queued {ix}"),
        );
        n(addr(&p.handed[ix]), format!("handed {ix}"));
        n(addr(&p.slots[ix].timers), format!("slot {ix} timers"));
        n(addr(&p.slots[ix].next_timer), format!("slot {ix} timer"));
        n(addr(&p.slots[ix].last_poll), format!("slot {ix} last_poll"));
    }
    if !p.dedicated.is_empty() {
        n(addr(&p.dedicated.free), "dedicated free list".into());
        for offset in 0..p.dedicated.len() {
            let ix = p.w + offset;
            let shard = &p.dedicated.shards[offset];
            n(addr(&shard.pending), format!("shard {offset} pending"));
            n(addr(&shard.leased), format!("shard {offset} leased"));
            n(addr(&shard.parked), format!("shard {offset} parked"));
            n(addr(&p.handed[ix]), format!("handed {ix}"));
            n(addr(&p.slots[ix].timers), format!("slot {ix} timers"));
            n(addr(&p.slots[ix].next_timer), format!("slot {ix} timer"));
            n(addr(&p.slots[ix].last_poll), format!("slot {ix} last_poll"));
        }
    }
    for id in 0..units {
        let u = super::unit_raw(id).unwrap();
        n(addr(u.state()), format!("unit {id} state"));
        n(addr(&u.extensions().pending), format!("unit {id} xpending"));
        n(
            addr(&u.extensions().arrivals),
            format!("unit {id} arrivals"),
        );
        n(addr(&u.wake().inside), format!("unit {id} inside"));
        n(
            addr(&u.wake().last_worker),
            format!("unit {id} last_worker"),
        );
    }
    for (i, f) in super::FLAG.iter().enumerate() {
        n(addr(f), format!("flag {i}"));
    }
    // Statistics counters and the untied switch are not protocol state.
    st.quiet.push((
        addr(&super::USTATS),
        addr(&super::USTATS) + size_of_val(&super::USTATS),
    ));
    let mode = crate::unit::mode_address();
    st.quiet.push((mode, mode + 1));
}

pub(super) fn kslots(pollers: &hirsel_rt_reactor::SlotPollers) -> Vec<super::KSlot> {
    pollers
        .init_all()
        .unwrap()
        .into_iter()
        .map(|p| super::KSlot {
            handle: p.handle(),
            waker: p.waker().expect("the checker's slots use epoll pollers"),
            wake: false,
            edges: std::collections::VecDeque::new(),
        })
        .collect()
}
