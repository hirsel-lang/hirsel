//! Linux `SO_TIMESTAMPING` RX cmsg extraction, per-send TX `cmsg`, and `MSG_ERRQUEUE` draining.
use hirsel_core_net::tcp_options::{
    RxStamp, TimestampConfig, TimestampDomain, TimestampMask, TxStamp,
};
#[cfg(target_os = "linux")]
use hirsel_core_net::tcp_options::{StampQuality, TxStage};
#[cfg(target_os = "linux")]
use std::{io, mem::size_of, ptr};

#[cfg(target_os = "linux")]
pub(crate) const SO_TIMESTAMPING: i32 = 37;
#[cfg(target_os = "linux")]
pub(crate) const SCM_TIMESTAMPING: i32 = 37;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_TX_HARDWARE: u32 = 1 << 0;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_TX_SOFTWARE: u32 = 1 << 1;
#[cfg(target_os = "linux")]
pub(crate) const SOF_TIMESTAMPING_RX_HARDWARE: u32 = 1 << 2;
#[cfg(target_os = "linux")]
pub(crate) const SOF_TIMESTAMPING_RX_SOFTWARE: u32 = 1 << 3;
#[cfg(target_os = "linux")]
pub(crate) const SOF_TIMESTAMPING_SOFTWARE: u32 = 1 << 4;
#[cfg(target_os = "linux")]
pub(crate) const SOF_TIMESTAMPING_RAW_HARDWARE: u32 = 1 << 6;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_TX_SCHED: u32 = 1 << 8;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_TX_ACK: u32 = 1 << 9;
#[cfg(target_os = "linux")]
pub(crate) const SOF_TIMESTAMPING_OPT_TSONLY: u32 = 1 << 11;

#[cfg(target_os = "linux")]
const SO_EE_ORIGIN_TIMESTAMPING: u8 = 4;
#[cfg(target_os = "linux")]
const SCM_TSTAMP_SND: u32 = 0;
#[cfg(target_os = "linux")]
const SCM_TSTAMP_SCHED: u32 = 1;
#[cfg(target_os = "linux")]
const SCM_TSTAMP_ACK: u32 = 2;

#[cfg(target_os = "linux")]
#[repr(C)]
union RxCmsgBuf {
    bytes: [u8; 128],
    _align: libc::cmsghdr,
}

#[cfg(target_os = "linux")]
#[repr(C)]
union TxCmsgBuf {
    bytes: [u8; 64],
    _align: libc::cmsghdr,
}

#[cfg(target_os = "linux")]
#[repr(C)]
union ErrqCmsgBuf {
    bytes: [u8; 512],
    _align: libc::cmsghdr,
}

#[cfg(target_os = "linux")]
#[inline]
pub(crate) fn timespec_to_ns(ts: libc::timespec) -> Option<u64> {
    if ts.tv_sec < 0 || ts.tv_nsec < 0 || (ts.tv_sec == 0 && ts.tv_nsec == 0) {
        return None;
    }
    (ts.tv_sec as u64)
        .checked_mul(1_000_000_000)?
        .checked_add(ts.tv_nsec as u64)
}

#[cfg(target_os = "linux")]
pub(crate) fn parse_scm_timestamping_bytes(value: &[u8]) -> Option<[libc::timespec; 3]> {
    if value.len() < size_of::<[libc::timespec; 3]>() {
        return None;
    }
    // SAFETY: `value` has at least `size_of::<[libc::timespec; 3]>()` readable bytes.
    Some(unsafe { ptr::read_unaligned(value.as_ptr().cast::<[libc::timespec; 3]>()) })
}

#[cfg(target_os = "linux")]
#[inline]
unsafe fn read_scm_timestamping(cmsg: *const libc::cmsghdr) -> Option<[libc::timespec; 3]> {
    // SAFETY: caller validated `cmsg` points into an initialized msghdr control buffer.
    unsafe {
        let needed = libc::CMSG_LEN(size_of::<[libc::timespec; 3]>() as u32) as usize;
        if ((*cmsg).cmsg_len as usize) < needed {
            return None;
        }
        Some(ptr::read_unaligned(
            libc::CMSG_DATA(cmsg).cast::<[libc::timespec; 3]>(),
        ))
    }
}

/// Receive bytes via `recvmsg` with a 128-byte stack `cmsg` buffer and extract a domain-pure
/// TCP `RxStamp` (`Software` -> `ts[0]`, `Hardware` -> `ts[2]` with no silent SW fallback).
/// Returns `Ok((0, None))` on EOF.
#[cfg(target_os = "linux")]
pub(crate) fn recv_stamped_fd(
    fd: i32,
    out: &mut [u8],
    domain: TimestampDomain,
    flags: i32,
) -> Result<(usize, Option<RxStamp>), i32> {
    let mut iov = libc::iovec {
        iov_base: out.as_mut_ptr().cast(),
        iov_len: out.len(),
    };
    let mut cbuf = RxCmsgBuf { bytes: [0u8; 128] };
    // SAFETY: zeroed msghdr with valid stack iov and aligned 128-byte control buffer.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &raw mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = unsafe { cbuf.bytes.as_mut_ptr().cast() };
    msg.msg_controllen = size_of::<RxCmsgBuf>() as _;

    // SAFETY: live descriptor and pinned stack msghdr/buffers.
    let n = unsafe { libc::recvmsg(fd, &raw mut msg, flags) };
    if n < 0 {
        return Err(io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO));
    }
    if n == 0 {
        return Ok((0, None));
    }

    let mut parsed: Option<[libc::timespec; 3]> = None;
    // SAFETY: `msg` was populated by `recvmsg` using our valid control buffer.
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(&raw const msg);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == SCM_TIMESTAMPING {
                parsed = read_scm_timestamping(cmsg);
                break;
            }
            cmsg = libc::CMSG_NXTHDR(&raw const msg, cmsg);
        }
    }

    let stamp = match parsed {
        Some(ts) => {
            let selected = match domain {
                TimestampDomain::Software => ts[0],
                TimestampDomain::Hardware => ts[2],
            };
            match timespec_to_ns(selected) {
                Some(ns) => RxStamp {
                    domain,
                    quality: StampQuality::Coalesced,
                    ns,
                },
                None => RxStamp {
                    domain,
                    quality: StampQuality::Unavailable,
                    ns: 0,
                },
            }
        }
        None => RxStamp {
            domain,
            quality: StampQuality::Unavailable,
            ns: 0,
        },
    };
    Ok((n as usize, Some(stamp)))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn recv_stamped_fd(
    _fd: i32,
    _out: &mut [u8],
    _domain: TimestampDomain,
    _flags: i32,
) -> Result<(usize, Option<RxStamp>), i32> {
    Err(libc::EOPNOTSUPP)
}

/// Nonblocking `sendmsg` with a per-send `SOL_SOCKET / SO_TIMESTAMPING` control message.
#[cfg(target_os = "linux")]
pub(crate) fn send_stamped_fd(
    fd: i32,
    prefix: &[u8],
    tail: &[u8],
    mask: TimestampMask,
) -> Result<usize, i32> {
    let mut tx_flags: u32 = 0;
    if mask.tx_sched {
        tx_flags |= SOF_TIMESTAMPING_TX_SCHED;
    }
    if mask.tx_sw {
        tx_flags |= SOF_TIMESTAMPING_TX_SOFTWARE;
    }
    if mask.tx_hw {
        tx_flags |= SOF_TIMESTAMPING_TX_HARDWARE;
    }
    if mask.tx_ack {
        tx_flags |= SOF_TIMESTAMPING_TX_ACK;
    }

    let mut iovs = [
        libc::iovec {
            iov_base: ptr::null_mut(),
            iov_len: 0,
        },
        libc::iovec {
            iov_base: ptr::null_mut(),
            iov_len: 0,
        },
    ];
    let mut iov_len = 0usize;
    if !prefix.is_empty() {
        iovs[iov_len] = libc::iovec {
            iov_base: prefix.as_ptr().cast_mut().cast(),
            iov_len: prefix.len(),
        };
        iov_len += 1;
    }
    if !tail.is_empty() {
        iovs[iov_len] = libc::iovec {
            iov_base: tail.as_ptr().cast_mut().cast(),
            iov_len: tail.len(),
        };
        iov_len += 1;
    }

    let mut cbuf = TxCmsgBuf { bytes: [0u8; 64] };
    // SAFETY: stack msghdr with valid iovecs and aligned 64-byte control buffer for 1 u32 cmsg.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = iovs.as_mut_ptr();
        msg.msg_iovlen = iov_len as _;
        msg.msg_control = cbuf.bytes.as_mut_ptr().cast();
        msg.msg_controllen = libc::CMSG_SPACE(size_of::<u32>() as u32) as _;
        let cmsg = libc::CMSG_FIRSTHDR(&raw const msg);
        debug_assert!(!cmsg.is_null());
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = SO_TIMESTAMPING;
        (*cmsg).cmsg_len = libc::CMSG_LEN(size_of::<u32>() as u32) as _;
        ptr::copy_nonoverlapping(
            (&raw const tx_flags).cast::<u8>(),
            libc::CMSG_DATA(cmsg),
            size_of::<u32>(),
        );
        let flags = libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT;
        loop {
            let n = libc::sendmsg(fd, &raw const msg, flags);
            if n >= 0 {
                return Ok(n as usize);
            }
            let errno = io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or(libc::EIO);
            if errno != libc::EINTR {
                return Err(errno);
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn send_stamped_fd(
    _fd: i32,
    _prefix: &[u8],
    _tail: &[u8],
    _mask: TimestampMask,
) -> Result<usize, i32> {
    Err(libc::EOPNOTSUPP)
}

#[cfg(target_os = "linux")]
enum ErrqOutcome {
    Empty,
    Ignored,
    Stamp {
        seq: u32,
        stage: TxStage,
        domain: TimestampDomain,
        ns: u64,
    },
}

#[cfg(target_os = "linux")]
fn recv_errqueue_one(fd: i32, config: TimestampConfig) -> ErrqOutcome {
    let mut cbuf = ErrqCmsgBuf { bytes: [0u8; 512] };
    // SAFETY: stack msghdr with zero iovecs (`OPT_TSONLY`) and aligned 512-byte cmsg buffer.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_control = unsafe { cbuf.bytes.as_mut_ptr().cast() };
    msg.msg_controllen = size_of::<ErrqCmsgBuf>() as _;

    loop {
        // SAFETY: live descriptor and pinned stack msghdr.
        let n = unsafe { libc::recvmsg(fd, &raw mut msg, libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT) };
        if n < 0 {
            let errno = io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or(libc::EIO);
            if errno == libc::EINTR {
                continue;
            }
            return ErrqOutcome::Empty;
        }
        break;
    }

    let mut ts: Option<[libc::timespec; 3]> = None;
    let mut err: Option<libc::sock_extended_err> = None;
    // SAFETY: `msg` was populated by `recvmsg(MSG_ERRQUEUE)`.
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(&raw const msg);
        while !cmsg.is_null() {
            let level = (*cmsg).cmsg_level;
            let ty = (*cmsg).cmsg_type;
            if level == libc::SOL_SOCKET && ty == SCM_TIMESTAMPING {
                ts = read_scm_timestamping(cmsg);
            } else if (level == libc::IPPROTO_IP && ty == libc::IP_RECVERR)
                || (level == libc::IPPROTO_IPV6 && ty == libc::IPV6_RECVERR)
            {
                let needed = libc::CMSG_LEN(size_of::<libc::sock_extended_err>() as u32) as usize;
                if ((*cmsg).cmsg_len as usize) >= needed {
                    err = Some(ptr::read_unaligned(
                        libc::CMSG_DATA(cmsg).cast::<libc::sock_extended_err>(),
                    ));
                }
            }
            cmsg = libc::CMSG_NXTHDR(&raw const msg, cmsg);
        }
    }

    let (Some(ts), Some(ee)) = (ts, err) else {
        return ErrqOutcome::Ignored;
    };
    if ee.ee_origin != SO_EE_ORIGIN_TIMESTAMPING {
        return ErrqOutcome::Ignored;
    }

    let mapped = match ee.ee_info {
        SCM_TSTAMP_SCHED => {
            timespec_to_ns(ts[0]).map(|ns| (TxStage::Sched, TimestampDomain::Software, ns))
        }
        SCM_TSTAMP_SND => {
            if matches!(config.domain, TimestampDomain::Hardware)
                && let Some(hw_ns) = timespec_to_ns(ts[2])
            {
                Some((TxStage::Hardware, TimestampDomain::Hardware, hw_ns))
            } else if config.mask.tx_hw && !config.mask.tx_sw {
                // tx_hw-only requested and NIC delivered zero hardware stamp: never fabricate HW.
                None
            } else {
                timespec_to_ns(ts[0]).map(|ns| (TxStage::Software, TimestampDomain::Software, ns))
            }
        }
        SCM_TSTAMP_ACK => {
            timespec_to_ns(ts[0]).map(|ns| (TxStage::Ack, TimestampDomain::Software, ns))
        }
        _ => None,
    };

    match mapped {
        Some((stage, domain, ns)) => ErrqOutcome::Stamp {
            seq: ee.ee_data,
            stage,
            domain,
            ns,
        },
        None => ErrqOutcome::Ignored,
    }
}

/// Drain up to `batch_limit` entries from `MSG_ERRQUEUE` on `fd` and query `SO_ERROR`.
/// Returns `(hit_batch_cap, so_error)`.
#[cfg(target_os = "linux")]
pub(crate) fn drain_errqueue_fd(
    fd: i32,
    user_key: Option<u64>,
    config: TimestampConfig,
    batch_limit: usize,
    mut on_stamp: impl FnMut(TxStamp),
) -> (bool, i32) {
    let limit = batch_limit.max(1);
    let mut drained = 0usize;
    let mut hit_cap = false;
    loop {
        if drained >= limit {
            hit_cap = true;
            break;
        }
        match recv_errqueue_one(fd, config) {
            ErrqOutcome::Empty => break,
            ErrqOutcome::Ignored => drained += 1,
            ErrqOutcome::Stamp {
                seq,
                stage,
                domain,
                ns,
            } => {
                drained += 1;
                if let Some(key) = user_key {
                    on_stamp(TxStamp {
                        key,
                        seq,
                        stage,
                        domain,
                        ns,
                    });
                }
            }
        }
    }
    let mut so_error = 0i32;
    let mut len = size_of::<i32>() as libc::socklen_t;
    // SAFETY: live descriptor and writable i32 output for SO_ERROR.
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_ERROR,
            (&raw mut so_error).cast(),
            &mut len,
        )
    };
    let real_error = if rc == 0 { so_error } else { 0 };
    (hit_cap, real_error)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn drain_errqueue_fd(
    _fd: i32,
    _user_key: Option<u64>,
    _config: TimestampConfig,
    _batch_limit: usize,
    _on_stamp: impl FnMut(TxStamp),
) -> (bool, i32) {
    (false, 0)
}
