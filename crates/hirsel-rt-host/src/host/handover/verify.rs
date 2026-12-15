//! Before Prepared, verify both provenance and effective options. Never read
//! SO_ERROR here. A reset queued during escrow belongs to the active reader.
use super::{Error, HandoverSocketMeta, Origin};
use crate::host::tcp_options::{
    TcpOptionError, check_buffer_readback, check_open_allowances, get_int,
};
use crate::net::{Address, TcpOrigin};
use hirsel_core_net::{AddressDirection, GrantRule};
use hirsel_rt_reactor::TcpSocketState;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd};

pub(super) fn address(a: SocketAddr) -> Address {
    let (family, bits) = match a.ip() {
        IpAddr::V4(v) => (0, u128::from(u32::from(v))),
        IpAddr::V6(v) => (1, u128::from(v)),
    };
    Address {
        family,
        hi: (bits >> 64) as u64,
        lo: bits as u64,
        port: a.port(),
    }
}

pub(super) fn origin(origin: Origin) -> TcpOrigin {
    match origin {
        Origin::Connected(a) => TcpOrigin::Connected(address(a)),
        Origin::Accepted(port) => TcpOrigin::Accepted(port),
        Origin::Listener(port) => TcpOrigin::Listener(port),
    }
}

pub(super) fn identity(
    fd: BorrowedFd<'_>,
    listener: bool,
) -> Result<(SocketAddr, Option<SocketAddr>), Error> {
    let raw = fd.as_raw_fd();
    let socket = |key| get_int(raw, libc::SOL_SOCKET, key).map_err(|_| Error::UnsupportedSocket);
    if socket(libc::SO_TYPE)? != libc::SOCK_STREAM
        || hirsel_rt_kernel::host::sys::listening(raw).map_err(|_| Error::UnsupportedSocket)?
            != listener
    {
        return Err(Error::UnsupportedSocket);
    }
    #[cfg(target_os = "linux")]
    if socket(libc::SO_PROTOCOL)? != libc::IPPROTO_TCP
        || socket(libc::SO_TIMESTAMPING)? & ((1 << 0) | (1 << 1) | (1 << 7) | (1 << 8) | (1 << 9))
            != 0
    {
        return Err(Error::UnsupportedSocket);
    }
    // SAFETY: fd stays borrowed, and ManuallyDrop prevents a second close.
    let stream = std::mem::ManuallyDrop::new(unsafe { TcpStream::from_raw_fd(raw) });
    let local = stream.local_addr().map_err(|_| Error::UnsupportedSocket)?;
    if listener
        && local.is_ipv6()
        && local.ip().is_unspecified()
        && get_int(raw, libc::IPPROTO_IPV6, libc::IPV6_V6ONLY) != Ok(1)
    {
        return Err(Error::UnsupportedSocket);
    }
    let peer = if listener {
        None
    } else {
        Some(stream.peer_addr().map_err(|_| Error::UnsupportedSocket)?)
    };
    Ok((local, peer))
}

pub(super) fn verify(
    fd: BorrowedFd<'_>,
    meta: &HandoverSocketMeta,
    rows: &[GrantRule],
    ceiling: Option<hirsel_core_net::tcp_options::SocketCeiling>,
    clock: bool,
) -> Result<(TcpSocketState, SocketAddr, Option<SocketAddr>), Error> {
    let raw = fd.as_raw_fd();
    let (local, peer) = identity(fd, matches!(meta.origin, Origin::Listener(_)))?;
    let (dir, addr) = match meta.origin {
        Origin::Connected(p) if Some(p) == peer => (AddressDirection::Connect, address(p)),
        Origin::Accepted(port) | Origin::Listener(port) if port == local.port() => {
            (AddressDirection::Listen, address(local))
        }
        _ => return Err(Error::Denied),
    };
    let addresses = || rows.iter().filter_map(GrantRule::as_address);
    if !addresses().any(|r| r.permits(dir, addr.family, addr.hi, addr.lo, addr.port))
        || (dir == AddressDirection::Connect
            && hirsel_core_net::public_only(addresses(), addr.family, addr.hi, addr.lo, addr.port)
            && hirsel_core_net::own_address::holds(
                addr.family,
                (u128::from(addr.hi) << 64) | u128::from(addr.lo),
            ) != Ok(false))
    {
        return Err(Error::Denied);
    }
    let opts = meta.options;
    if opts.stamps.is_some_and(|s| s.mask.any_tx()) {
        return Err(Error::UnsupportedSocket);
    }
    if opts.stamps.is_some() && !clock {
        return Err(Error::Denied);
    }
    let int = |level, key| {
        get_int(raw, level, key)
            .map(|v| v as u32)
            .map_err(|_| Error::OptionUnsupported)
    };
    let tcp = |key| int(libc::IPPROTO_TCP, key);
    let sock = |key| int(libc::SOL_SOCKET, key);
    #[cfg(target_os = "linux")]
    let (idle, lowat) = (libc::TCP_KEEPIDLE, libc::TCP_NOTSENT_LOWAT);
    #[cfg(target_vendor = "apple")]
    let (idle, lowat) = (libc::TCP_KEEPALIVE, 0x201);
    let keep = hirsel_core_net::tcp_options::TcpKeepalive {
        idle_s: tcp(idle)?,
        interval_s: tcp(libc::TCP_KEEPINTVL)?,
        count: tcp(libc::TCP_KEEPCNT)?,
    };
    if (tcp(libc::TCP_NODELAY)? != 0) != opts.nodelay
        || (sock(libc::SO_KEEPALIVE)? != 0).then_some(keep) != opts.keepalive
        || tcp(lowat)? != opts.notsent_lowat
    {
        return Err(Error::Denied);
    }
    #[cfg(target_os = "linux")]
    if tcp(libc::TCP_USER_TIMEOUT)? != opts.user_timeout_ms
        || sock(libc::SO_BUSY_POLL)? != opts.busy_poll_us
        || sock(libc::SO_TIMESTAMPING)?
            != opts.stamps.map_or(0, |s| {
                super::super::tcp_stamps::linux_timestamping_flags(s, false)
            })
    {
        return Err(Error::Denied);
    }
    #[cfg(target_vendor = "apple")]
    if opts.quick_ack
        || opts.user_timeout_ms != 0
        || opts.busy_poll_us != 0
        || opts.stamps.is_some()
    {
        return Err(Error::OptionUnsupported);
    }
    let mut verified = opts;
    for (name, request) in [
        (libc::SO_RCVBUF, &mut verified.recv_bytes),
        (libc::SO_SNDBUF, &mut verified.send_bytes),
    ] {
        let actual = sock(name)?;
        check_buffer_readback(raw, name, *request).map_err(|_| Error::Exhausted)?;
        // Auto-tuning can enlarge the live queues beyond their opening hints.
        let nominal = if cfg!(target_os = "linux") {
            actual.div_ceil(2)
        } else {
            actual
        };
        *request = nominal.max(*request);
    }
    if ceiling.is_some_and(|c| !c.permits_tcp(&verified)) {
        return Err(Error::Denied);
    }
    let charge = check_open_allowances(&verified).map_err(|e| match e {
        TcpOptionError::Unsupported => Error::OptionUnsupported,
        TcpOptionError::Invalid => Error::Denied,
        _ => Error::Exhausted,
    })?;
    // SAFETY: the descriptor is live and these operations preserve ownership.
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags < 0
            || libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0
            || libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) < 0
        {
            return Err(Error::UnsupportedSocket);
        }
        #[cfg(target_vendor = "apple")]
        {
            let one = 1i32;
            if libc::setsockopt(
                raw,
                libc::SOL_SOCKET,
                libc::SO_NOSIGPIPE,
                (&raw const one).cast(),
                4,
            ) < 0
            {
                return Err(Error::UnsupportedSocket);
            }
        }
    }
    Ok((TcpSocketState::new(opts, Some(charge)), local, peer))
}
