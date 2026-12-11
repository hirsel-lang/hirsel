//! Per-socket TCP option metadata, kernel buffer charge, and timestamp state accessors on `Sockets`.
use super::Sockets;
use crate::TcpSocketState;
use hirsel_core_net::tcp_options::{RxStamp, TcpOptions, TimestampDomain};
use std::os::fd::AsRawFd;

pub(crate) mod stamps;

impl Sockets {
    /// Attach TCP option metadata and kernel buffer charge to a live native TCP descriptor.
    pub fn set_tcp_state(&mut self, key: u64, state: TcpSocketState) {
        self.record_mut(key).tcp = Some(state);
    }

    /// Stored `TcpOptions` for a native TCP socket or listener (`None` for Unix/pipe/terminal).
    pub fn tcp_options(&self, key: u64) -> Option<TcpOptions> {
        self.record(key).tcp.as_ref().map(|state| state.options)
    }

    /// Mutable stored `TcpOptions` for live single-field updates (`tcp_set_option`).
    pub fn tcp_options_mut(&mut self, key: u64) -> Option<&mut TcpOptions> {
        self.record_mut(key)
            .tcp
            .as_mut()
            .map(|state| &mut state.options)
    }

    /// Whether this descriptor is a native TCP socket opened with `stamps: Some(_)`.
    pub fn has_tcp_stamps(&self, key: u64) -> bool {
        self.record(key)
            .tcp
            .as_ref()
            .is_some_and(|state| state.options.stamps.is_some())
    }

    /// Mark that `SOF_TIMESTAMPING_OPT_ID` is now armed on this connected TX-stamped TCP socket.
    pub fn mark_tx_opt_id_armed(&mut self, key: u64) {
        if let Some(state) = self.record_mut(key).tcp.as_mut() {
            state.tx_opt_id_armed = true;
        }
    }

    /// Advance the socket's wrapping `u32` committed TX byte cursor by `committed` bytes
    /// and return the Linux `OPT_ID` `tskey` of the last committed byte.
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

    /// Take any real `SO_ERROR` preserved when draining `MSG_ERRQUEUE` on a TX-stamped socket.
    pub fn take_pending_error(&mut self, key: u64) -> Option<i32> {
        self.record_mut(key)
            .tcp
            .as_mut()
            .and_then(|state| state.pending_error.take())
    }

    /// Nonblocking `recvmsg` with `SCM_TIMESTAMPING` extraction for direct `recv_stamped`.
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

    /// Reserved `host.tcp.kernel_bytes` charge held by this native TCP socket, if any.
    pub fn tcp_charge_bytes(&self, key: u64) -> Option<u64> {
        self.record(key)
            .tcp
            .as_ref()
            .and_then(|state| state.charge.as_ref())
            .map(crate::TcpKernelCharge::bytes)
    }
}
