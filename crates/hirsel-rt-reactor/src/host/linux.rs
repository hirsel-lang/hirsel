//! UDP on Linux: batched `sendmmsg`/`recvmmsg`, GSO (`UDP_SEGMENT`) and GRO
//! (`UDP_GRO`), and path-MTU probing that sets DF without trusting the cache.
use crate::reactor::tcp::stamps::{
    SCM_TIMESTAMPING, SO_TIMESTAMPING, SOF_TIMESTAMPING_OPT_TSONLY, SOF_TIMESTAMPING_RAW_HARDWARE,
    SOF_TIMESTAMPING_RX_HARDWARE, SOF_TIMESTAMPING_RX_SOFTWARE, SOF_TIMESTAMPING_SOFTWARE,
    parse_scm_timestamping_bytes, timespec_to_ns,
};
use hirsel_core_net::tcp_options::{RxStamp, StampQuality, TimestampConfig, TimestampDomain};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
};

/// One message of a batch, with the byte count the kernel reports.
pub(crate) type Message = libc::mmsghdr;
/// Control messages align to the C `long`.
pub(crate) const CMSG_ALIGN: usize = size_of::<usize>();
/// The send-side IPv4 TOS control carries a C `int`.
pub(crate) type Tos = i32;
/// The control message type that reports a received IPv4 TOS byte.
pub(crate) const TOS_RECEIVED: i32 = libc::IP_TOS;
/// The control message that sends a train of equal segments, when the host has one.
pub(crate) const SEGMENT: Option<(i32, i32)> = Some((libc::SOL_UDP, libc::UDP_SEGMENT));
/// The control message that reports a coalesced receive's segment size.
pub(crate) const COALESCED: Option<(i32, i32)> = Some((libc::SOL_UDP, libc::UDP_GRO));

/// A nonblocking close-on-exec UDP socket with ECN reception and DF set. `coalesce`
/// asks the kernel to coalesce received trains. Nonzero `recv_bytes` / `send_bytes`
/// request explicit `SO_RCVBUF` / `SO_SNDBUF` sizes; Linux doubles the requested
/// value internally (`socket(7)`) and silently clamps to `net.core.{r,w}mem_max`,
/// so each read-back must be at least `2 * requested` or creation fails with `ENOBUFS`.
pub(crate) fn socket(
    v6: bool,
    coalesce: bool,
    recv_bytes: u32,
    send_bytes: u32,
    busy_poll_us: u32,
    stamps: Option<TimestampConfig>,
) -> io::Result<OwnedFd> {
    let family = if v6 { libc::AF_INET6 } else { libc::AF_INET };
    // SAFETY: socket has no caller memory operands and returns a fresh descriptor.
    let fd = super::checked(unsafe {
        libc::socket(
            family,
            libc::SOCK_DGRAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            libc::IPPROTO_UDP,
        )
    })?;
    // SAFETY: the successful socket call transferred its ownership.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let set_buffer = |name, requested: u32| -> io::Result<()> {
        if requested == 0 {
            return Ok(());
        }
        let value =
            i32::try_from(requested).map_err(|_| io::Error::from_raw_os_error(libc::ENOBUFS))?;
        super::set_option(&fd, libc::SOL_SOCKET, name, value)?;
        let actual = super::get_option(&fd, libc::SOL_SOCKET, name)?;
        if actual < 0 || (actual as u64) < u64::from(requested) * 2 {
            return Err(io::Error::from_raw_os_error(libc::ENOBUFS));
        }
        Ok(())
    };
    set_buffer(libc::SO_RCVBUF, recv_bytes)?;
    set_buffer(libc::SO_SNDBUF, send_bytes)?;
    if busy_poll_us > 0 {
        let value =
            i32::try_from(busy_poll_us).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
        if let Err(err) = super::set_option(&fd, libc::SOL_SOCKET, libc::SO_BUSY_POLL, value) {
            if err.raw_os_error() == Some(libc::EPERM) {
                return Err(io::Error::from_raw_os_error(libc::ENOBUFS));
            }
            return Err(err);
        }
        let actual = super::get_option(&fd, libc::SOL_SOCKET, libc::SO_BUSY_POLL)
            .map_err(|_| io::Error::from_raw_os_error(libc::ENOBUFS))?;
        if actual < 0 || (actual as u32) < busy_poll_us {
            return Err(io::Error::from_raw_os_error(libc::ENOBUFS));
        }
    }
    if let Some(cfg) = stamps {
        let mut flags = SOF_TIMESTAMPING_SOFTWARE;
        if matches!(cfg.domain, TimestampDomain::Hardware) {
            flags |= SOF_TIMESTAMPING_RAW_HARDWARE;
        }
        if cfg.mask.rx {
            flags |= match cfg.domain {
                TimestampDomain::Software => SOF_TIMESTAMPING_RX_SOFTWARE,
                TimestampDomain::Hardware => SOF_TIMESTAMPING_RX_HARDWARE,
            };
        }
        if cfg.mask.any_tx() {
            flags |= SOF_TIMESTAMPING_OPT_TSONLY;
        }
        super::set_option(&fd, libc::SOL_SOCKET, SO_TIMESTAMPING, flags as i32)?;
    }
    if v6 {
        super::set_option(&fd, libc::IPPROTO_IPV6, libc::IPV6_V6ONLY, 1)?;
    }
    configure(&fd, v6, coalesce)?;
    Ok(fd)
}

/// Extract a domain-pure Linux `SCM_TIMESTAMPING` UDP RX stamp (`Software -> ts[0]`,
/// `Hardware -> ts[2]` with no silent SW fallback).
pub(crate) fn extract_rx_stamp(
    level: i32,
    ty: i32,
    value: &[u8],
    domain: TimestampDomain,
) -> Option<Option<u64>> {
    if level != libc::SOL_SOCKET || ty != SCM_TIMESTAMPING {
        return None;
    }
    let ts = parse_scm_timestamping_bytes(value)?;
    let selected = match domain {
        TimestampDomain::Software => ts[0],
        TimestampDomain::Hardware => ts[2],
    };
    Some(timespec_to_ns(selected))
}

pub(crate) fn finalize_rx_stamp(
    domain: TimestampDomain,
    raw_ns: Option<Option<u64>>,
    coalesced: bool,
) -> RxStamp {
    match raw_ns.flatten() {
        Some(ns) => RxStamp {
            domain,
            quality: if coalesced {
                StampQuality::Coalesced
            } else {
                StampQuality::Exact
            },
            ns,
        },
        None => RxStamp {
            domain,
            quality: StampQuality::Unavailable,
            ns: 0,
        },
    }
}

/// Apply ECN, DF, optional GRO, close-on-exec and nonblocking mode to a UDP socket.
pub(crate) fn configure(fd: &OwnedFd, v6: bool, coalesce: bool) -> io::Result<()> {
    // SAFETY: integer fcntl requests on the owned descriptor.
    unsafe {
        super::checked(libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC))?;
        let flags = super::checked(libc::fcntl(fd.as_raw_fd(), libc::F_GETFL))?;
        super::checked(libc::fcntl(
            fd.as_raw_fd(),
            libc::F_SETFL,
            flags | libc::O_NONBLOCK,
        ))?;
    }
    let option = |level, name, value| super::set_option(fd, level, name, value);
    if v6 {
        option(libc::IPPROTO_IPV6, libc::IPV6_RECVTCLASS, 1)?;
        option(
            libc::IPPROTO_IPV6,
            libc::IPV6_MTU_DISCOVER,
            libc::IPV6_PMTUDISC_PROBE,
        )?;
    } else {
        option(libc::IPPROTO_IP, libc::IP_RECVTOS, 1)?;
        option(
            libc::IPPROTO_IP,
            libc::IP_MTU_DISCOVER,
            libc::IP_PMTUDISC_PROBE,
        )?;
    }
    if coalesce {
        option(libc::SOL_UDP, libc::UDP_GRO, 1)?;
    }
    Ok(())
}

/// Linux addresses carry no length byte.
pub(crate) fn sized(_raw: &mut libc::sockaddr_storage, _len: libc::socklen_t) {}

/// Send a batch without blocking: the count of messages sent, or -1 with errno
/// when the first could not be.
///
/// # Safety
/// Every header names live addresses, vectors and control data.
pub(crate) unsafe fn send(fd: RawFd, messages: &mut [Message]) -> i32 {
    // SAFETY: by the contract.
    unsafe {
        libc::sendmmsg(
            fd,
            messages.as_mut_ptr(),
            messages.len() as u32,
            libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
        )
    }
}

/// Receive a batch without blocking. Each `msg_len` is the datagram's whole
/// length, even when the vector truncated it.
///
/// # Safety
/// Every header names live, writable address, control and payload space.
pub(crate) unsafe fn receive(fd: RawFd, messages: &mut [Message]) -> i32 {
    // SAFETY: by the contract.
    unsafe {
        libc::recvmmsg(
            fd,
            messages.as_mut_ptr(),
            messages.len() as u32,
            libc::MSG_DONTWAIT | libc::MSG_TRUNC,
            std::ptr::null_mut(),
        )
    }
}

/// Default receive and send buffer bytes of a native TCP socket on Linux:
/// `net.ipv4.tcp_rmem[1]` and `net.ipv4.tcp_wmem[1]`, falling back to probing
/// a fresh `SOCK_STREAM` socket's `SO_RCVBUF` / `SO_SNDBUF`.
pub(crate) fn tcp_queue_bytes() -> io::Result<(u64, u64)> {
    let default_of = |name: &str| -> Option<u64> {
        let text = std::fs::read_to_string(format!("/proc/sys/net/ipv4/{name}")).ok()?;
        text.split_ascii_whitespace().nth(1)?.parse::<u64>().ok()
    };
    if let (Some(recv), Some(send)) = (default_of("tcp_rmem"), default_of("tcp_wmem"))
        && recv.saturating_add(send) != 0
    {
        return Ok((recv, send));
    }
    probed_tcp_queue_bytes()
}

fn probed_tcp_queue_bytes() -> io::Result<(u64, u64)> {
    // SAFETY: plain socket syscall returning a fresh owned descriptor.
    let fd = super::checked(unsafe {
        libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0)
    })?;
    // SAFETY: `fd` was just returned by `socket` and nothing else owns it.
    let socket = unsafe { OwnedFd::from_raw_fd(fd) };
    let recv = super::get_option(&socket, libc::SOL_SOCKET, libc::SO_RCVBUF)?;
    let send = super::get_option(&socket, libc::SOL_SOCKET, libc::SO_SNDBUF)?;
    if recv <= 0 || send <= 0 {
        return Err(io::Error::from_raw_os_error(libc::ENOBUFS));
    }
    Ok((recv as u64, send as u64))
}

use hirsel_core_layout as _;
unsafe extern "C" {
    pub(crate) fn hs_syscall6(nr: libc::c_long, ...) -> libc::c_long;
}

pub fn raw_result(rc: libc::c_long) -> io::Result<i32> {
    (rc >= 0)
        .then_some(rc as i32)
        .ok_or_else(|| io::Error::from_raw_os_error(-rc as i32))
}
