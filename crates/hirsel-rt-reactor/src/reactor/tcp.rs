use super::Sockets;
use crate::TcpSocketState;
use hirsel_core_net::tcp_options::{RxStamp, TcpOptions, TimestampDomain};
use std::{
    io,
    os::fd::{AsRawFd, OwnedFd},
    sync::Arc,
};

pub(crate) mod stamps;

impl Sockets {
    pub fn set_tcp_state(&mut self, key: u64, state: TcpSocketState) {
        self.record_mut(key).tcp = Some(state);
    }

    pub fn tcp_options(&self, key: u64) -> Option<TcpOptions> {
        self.record(key).tcp.as_ref().map(|state| state.options)
    }

    pub fn tcp_options_mut(&mut self, key: u64) -> Option<&mut TcpOptions> {
        self.record_mut(key)
            .tcp
            .as_mut()
            .map(|state| &mut state.options)
    }

    pub fn has_tcp_stamps(&self, key: u64) -> bool {
        self.record(key)
            .tcp
            .as_ref()
            .is_some_and(|state| state.options.stamps.is_some())
    }

    pub fn mark_tx_opt_id_armed(&mut self, key: u64) {
        if let Some(state) = self.record_mut(key).tcp.as_mut() {
            state.tx_opt_id_armed = true;
        }
    }

    pub fn advance_tx_cursor(&mut self, key: u64, committed: usize) -> u32 {
        let Some(state) = self.record_mut(key).tcp.as_mut() else {
            return 0;
        };
        if committed == 0 {
            return state.tx_byte_cursor;
        }
        let next = state.tx_byte_cursor.wrapping_add(committed as u32);
        state.tx_byte_cursor = next;
        next.wrapping_sub(1)
    }

    pub(super) fn take_pending_error(&mut self, key: u64) -> Option<i32> {
        self.record_mut(key)
            .tcp
            .as_mut()
            .and_then(|state| state.pending_error.take())
    }

    pub fn recv_stamped(
        &mut self,
        key: u64,
        out: &mut [u8],
        domain: TimestampDomain,
    ) -> Result<(usize, Option<RxStamp>), i32> {
        let fd = self.record(key).fd.as_raw_fd();
        loop {
            match stamps::recv_stamped_fd(fd, out, domain, 0) {
                Err(libc::EINTR) => continue,
                Ok((0, None)) => {
                    if let Some(errno) = self.take_pending_error(key) {
                        return Err(errno);
                    }
                    return Ok((0, None));
                }
                Err(libc::EAGAIN) => {
                    if let Some(errno) = self.take_pending_error(key) {
                        return Err(errno);
                    }
                    return Err(libc::EAGAIN);
                }
                other => return other,
            }
        }
    }

    #[cfg(test)]
    pub(super) fn tcp_charge_bytes(&self, key: u64) -> Option<u64> {
        self.record(key)
            .tcp
            .as_ref()
            .and_then(|state| state.charge.as_ref())
            .map(crate::TcpKernelCharge::bytes)
    }
}

impl Sockets {
    /// A staged endpoint remains in its linear batch. Suspending it removes
    /// poll interest while keeping its slot and charge reserved for rollback.
    /// The next arm or shared receive registers it again on demand.
    pub fn handover(
        &mut self,
        key: u64,
        suspend: bool,
    ) -> io::Result<(Arc<OwnedFd>, hirsel_core_net::tcp_options::TcpOptions, bool)> {
        let invalid = || io::Error::from_raw_os_error(libc::EINVAL);
        let index = ((key >> 2) as u32) as usize;
        let slot = self.slots.get(index).ok_or_else(invalid)?;
        let record = slot.record.as_ref().ok_or_else(invalid)?;
        let state = record.tcp.as_ref().ok_or_else(invalid)?;
        if key & 3 != 0
            || record.owners != 1
            || record.waiters != [None; 2]
            || record.shared.is_some()
            || record.lent.is_some()
            || record.reset
            || state.inherited
            || state.pending_error.is_some()
            || state.tx_opt_id_armed
            || state.options.stamps.is_some_and(|s| s.mask.any_tx())
        {
            return Err(invalid());
        }
        let info = (record.fd.clone(), state.options, record.abandoned);
        if suspend && record.registered {
            let tag = Self::registration_tag(self.shared_unit(), index, slot.generation);
            self.unregister(record, tag, false)?;
            let record = self.record_mut(key);
            record.registered = false;
            record.read_drained = false;
        }
        Ok(info)
    }
}

#[cfg(test)]
#[test]
fn handover_refuses_inherited_and_tx_stamped_descriptors_intact() {
    use crate::TcpSocketState;
    use hirsel_core_net::tcp_options::*;
    let mut sockets = Sockets::default();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _peer = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    let key = sockets.insert(stream.into()).unwrap();
    let fd = sockets.fd(key);
    let mut state = TcpSocketState::new(TcpOptions::default(), None);
    state.inherited = true;
    sockets.set_tcp_state(key, state);
    assert!(sockets.handover(key, true).is_err());
    let stamps = TimestampConfig {
        domain: TimestampDomain::Software,
        mask: TimestampMask {
            tx_ack: true,
            ..Default::default()
        },
    };
    sockets.set_tcp_state(
        key,
        TcpSocketState::new(
            TcpOptions {
                stamps: Some(stamps),
                ..Default::default()
            },
            None,
        ),
    );
    assert!(sockets.handover(key, true).is_err());
    assert_eq!(sockets.fd(key), fd);
    sockets.set_tcp_state(key, TcpSocketState::new(TcpOptions::default(), None));
    assert!(sockets.handover(key, true).is_ok());
    sockets.release(key);
}

#[cfg(test)]
#[test]
fn handover_eligibility_boundary_law() {
    use crate::{SharedDetached, TcpSocketState};
    use hirsel_core_net::tcp_options::*;

    let mut sockets = Sockets::default();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _peer = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    stream.set_nonblocking(true).unwrap();
    let key = sockets.insert(stream.into()).unwrap();
    let fd = sockets.fd(key);

    let assert_refused = |sockets: &mut Sockets, target: u64, label: &str| {
        let err = sockets
            .handover(target, true)
            .expect_err(&format!("{label} must be refused"));
        assert_eq!(err.raw_os_error(), Some(libc::EINVAL), "{label}");
        assert_eq!(sockets.fd(key), fd, "{label} must keep descriptor intact");
    };

    // Missing TcpSocketState is ineligible.
    assert_refused(&mut sockets, key, "missing tcp state");

    // Plain TCP with owners == 1 is eligible.
    sockets.set_tcp_state(key, TcpSocketState::new(TcpOptions::default(), None));
    let (handed_fd, opts, abandoned) = sockets.handover(key, false).unwrap();
    assert_eq!(handed_fd.as_raw_fd(), fd);
    assert_eq!(opts, TcpOptions::default());
    assert!(!abandoned);

    // owners != 1 and split-half keys (key & 3 != 0) are refused until rejoined.
    let (r, w) = sockets.split(key);
    assert_refused(&mut sockets, key, "split owners != 1 (whole key)");
    assert_refused(&mut sockets, r, "split read half");
    assert_refused(&mut sockets, w, "split write half");

    let detach_reader = |sockets: &mut Sockets, r: u64| {
        if !sockets.shared_detach_reader_begin(r) {
            while !sockets.shared_detach_reader_ready(r) {
                let poller = sockets.poller().unwrap();
                if let Some(events) = poller.poll(Some(1_000_000)).unwrap() {
                    sockets.dispatch_polled(events, |_| {});
                }
            }
        }
        assert_eq!(
            sockets.shared_detach_reader_finish(r, &mut Vec::new()).0,
            SharedDetached::Live
        );
    };

    // shared.is_some() and lent.is_some() are refused via SharedReceive membership.
    let set = sockets.shared_open();
    sockets.shared_add(set, r, 1).unwrap();
    assert_refused(&mut sockets, key, "shared reader");
    sockets.shared_lend(set, w, 1).unwrap();
    assert_refused(&mut sockets, key, "shared reader + lent writer");
    detach_reader(&mut sockets, r);
    assert_refused(&mut sockets, key, "lent writer alone");
    assert!(sockets.shared_detach_writer(w));
    assert_refused(&mut sockets, key, "detached but still split");
    sockets.rejoin(key);
    assert!(sockets.handover(key, false).is_ok());

    // Isolate shared.is_some() and lent.is_some() with owners == 1 so neither depends on owners.
    let (r2, w2) = sockets.split(key);
    sockets.shared_add(set, r2, 2).unwrap();
    sockets.record_mut(key).owners = 1;
    assert_refused(&mut sockets, key, "isolated shared.is_some()");
    sockets.record_mut(key).owners = 6;
    detach_reader(&mut sockets, r2);
    sockets.shared_lend(set, w2, 2).unwrap();
    sockets.record_mut(key).owners = 1;
    assert_refused(&mut sockets, key, "isolated lent.is_some()");
    sockets.record_mut(key).owners = 6;
    assert!(sockets.shared_detach_writer(w2));
    sockets.rejoin(key);
    assert!(sockets.handover(key, false).is_ok());

    // Active read or write waiter is refused.
    sockets.record_mut(key).waiters[0] = Some(11);
    assert_refused(&mut sockets, key, "read waiter");
    sockets.record_mut(key).waiters[0] = None;
    sockets.record_mut(key).waiters[1] = Some(12);
    assert_refused(&mut sockets, key, "write waiter");
    sockets.record_mut(key).waiters[1] = None;
    assert!(sockets.handover(key, false).is_ok());

    // reset is refused.
    sockets.mark_reset(key);
    assert_refused(&mut sockets, key, "reset");
    sockets.record_mut(key).reset = false;
    assert!(sockets.handover(key, false).is_ok());

    // inherited is refused.
    sockets.record_mut(key).tcp.as_mut().unwrap().inherited = true;
    assert_refused(&mut sockets, key, "inherited");
    sockets.record_mut(key).tcp.as_mut().unwrap().inherited = false;
    assert!(sockets.handover(key, false).is_ok());

    // pending_error is refused until drained.
    sockets.record_mut(key).tcp.as_mut().unwrap().pending_error = Some(libc::ECONNRESET);
    assert_refused(&mut sockets, key, "pending_error");
    assert_eq!(sockets.take_pending_error(key), Some(libc::ECONNRESET));
    assert!(sockets.handover(key, false).is_ok());

    // tx_opt_id_armed is refused even without TX mask in options.
    sockets.mark_tx_opt_id_armed(key);
    assert_refused(&mut sockets, key, "tx_opt_id_armed");
    sockets
        .record_mut(key)
        .tcp
        .as_mut()
        .unwrap()
        .tx_opt_id_armed = false;
    assert!(sockets.handover(key, false).is_ok());

    // Every TX timestamp mask bit is refused; RX-only is eligible.
    for (label, mask) in [
        (
            "tx_sched",
            TimestampMask {
                tx_sched: true,
                ..Default::default()
            },
        ),
        (
            "tx_sw",
            TimestampMask {
                tx_sw: true,
                ..Default::default()
            },
        ),
        (
            "tx_hw",
            TimestampMask {
                tx_hw: true,
                ..Default::default()
            },
        ),
        (
            "tx_ack",
            TimestampMask {
                tx_ack: true,
                ..Default::default()
            },
        ),
        (
            "rx + tx_ack",
            TimestampMask {
                rx: true,
                tx_ack: true,
                ..Default::default()
            },
        ),
    ] {
        sockets.set_tcp_state(
            key,
            TcpSocketState::new(
                TcpOptions {
                    stamps: Some(TimestampConfig {
                        domain: TimestampDomain::Software,
                        mask,
                    }),
                    ..Default::default()
                },
                None,
            ),
        );
        assert_refused(&mut sockets, key, label);
    }

    let rx_only = TimestampConfig {
        domain: TimestampDomain::Software,
        mask: TimestampMask {
            rx: true,
            ..Default::default()
        },
    };
    sockets.set_tcp_state(
        key,
        TcpSocketState::new(
            TcpOptions {
                stamps: Some(rx_only),
                ..Default::default()
            },
            None,
        ),
    );
    let (_, handed_opts, _) = sockets.handover(key, true).unwrap();
    assert_eq!(handed_opts.stamps, Some(rx_only));
    assert_eq!(sockets.fd(key), fd);

    sockets.release(key);
}
