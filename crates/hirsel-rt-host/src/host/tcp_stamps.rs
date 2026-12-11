//! Linux `SO_TIMESTAMPING` socket setup, post-connect `OPT_ID` arming, and `RECV_STAMPED` step.
use crate::{
    host::tcp_options::{TcpOptionError, TcpRole},
    net::{NetworkRequest, TcpOptionRequest, other_code},
    os_net::{error, retry, signal},
};
#[cfg(target_os = "linux")]
use hirsel_core_net::tcp_options::TimestampDomain;
use hirsel_core_net::tcp_options::{RxStampAbi, TimestampConfig};
use hirsel_rt_kernel::provider::{Outcome, Request};
#[cfg(target_os = "linux")]
use std::mem::size_of;

#[cfg(target_os = "linux")]
const SO_TIMESTAMPING: i32 = 37;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_RX_HARDWARE: u32 = 1 << 2;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_RX_SOFTWARE: u32 = 1 << 3;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_SOFTWARE: u32 = 1 << 4;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_RAW_HARDWARE: u32 = 1 << 6;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_OPT_ID: u32 = 1 << 7;
#[cfg(target_os = "linux")]
const SOF_TIMESTAMPING_OPT_TSONLY: u32 = 1 << 11;

#[cfg(target_os = "linux")]
fn set_u32(fd: i32, level: i32, name: i32, value: u32) -> Result<(), i32> {
    // SAFETY: borrowed descriptor and initialized u32 socket option.
    retry(|| unsafe {
        libc::setsockopt(
            fd,
            level,
            name,
            (&raw const value).cast(),
            size_of::<u32>() as libc::socklen_t,
        ) as isize
    })
    .map(drop)
}

#[cfg(target_os = "linux")]
fn map_stamp_errno(code: i32) -> TcpOptionError {
    match code {
        libc::ENOPROTOOPT | libc::EOPNOTSUPP => TcpOptionError::Unsupported,
        other => TcpOptionError::Errno(other),
    }
}

/// Build the Linux `SO_TIMESTAMPING` socket-level flag mask.
/// Never sets socket-wide `SOF_TIMESTAMPING_TX_*`; TX flags go per-send via `cmsg` on `sendmsg`.
#[cfg(target_os = "linux")]
pub(crate) fn linux_timestamping_flags(stamps: TimestampConfig, include_opt_id: bool) -> u32 {
    let mut flags = SOF_TIMESTAMPING_SOFTWARE;
    if matches!(stamps.domain, TimestampDomain::Hardware) {
        flags |= SOF_TIMESTAMPING_RAW_HARDWARE;
    }
    if stamps.mask.rx {
        flags |= match stamps.domain {
            TimestampDomain::Software => SOF_TIMESTAMPING_RX_SOFTWARE,
            TimestampDomain::Hardware => SOF_TIMESTAMPING_RX_HARDWARE,
        };
    }
    if stamps.mask.any_tx() {
        flags |= SOF_TIMESTAMPING_OPT_TSONLY;
        if include_opt_id {
            flags |= SOF_TIMESTAMPING_OPT_ID;
        }
    }
    flags
}

/// Apply `SO_TIMESTAMPING` at socket open (`Connect`/`Listen`) or after `accept` (`Accept`).
/// Linux rejects `SOF_TIMESTAMPING_OPT_ID` on `TCP_CLOSE`/`TCP_LISTEN`, so `Connect` arms
/// `OPT_ID` in [`finalize_connected_timestamps`] immediately upon entering `TCP_ESTABLISHED`.
pub(crate) fn apply_socket_timestamps(
    fd: i32,
    stamps: TimestampConfig,
    role: TcpRole,
) -> Result<(), TcpOptionError> {
    #[cfg(target_os = "linux")]
    {
        let include_opt_id = matches!(role, TcpRole::Accept);
        let flags = linux_timestamping_flags(stamps, include_opt_id);
        set_u32(fd, libc::SOL_SOCKET, SO_TIMESTAMPING, flags).map_err(map_stamp_errno)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (fd, stamps, role);
        Err(TcpOptionError::Unsupported)
    }
}

/// Arm `SOF_TIMESTAMPING_OPT_ID` immediately after `connect()` enters `TCP_ESTABLISHED`
/// so kernel `tskey` tracks byte offsets from `0` in lockstep with `tx_byte_cursor`.
pub(crate) fn finalize_connected_timestamps(
    sockets: &mut hirsel_rt_reactor::Sockets,
    key: u64,
) -> Result<Outcome, i32> {
    if let Some(stamps) = sockets
        .tcp_options(key)
        .and_then(|opts| opts.stamps)
        .filter(|stamps| stamps.mask.any_tx())
    {
        #[cfg(target_os = "linux")]
        {
            let fd = sockets.fd(key);
            let flags = linux_timestamping_flags(stamps, true);
            set_u32(fd, libc::SOL_SOCKET, SO_TIMESTAMPING, flags)?;
            sockets.mark_tx_opt_id_armed(key);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = stamps;
            return Err(libc::EOPNOTSUPP);
        }
    }
    Ok(Outcome {
        value: key,
        ..Outcome::default()
    })
}

/// Native `RECV_STAMPED` attempt inside `os_net`: extracts `SCM_TIMESTAMPING` via `recvmsg`.
/// # Safety
/// `request.path` points to a pinned `TcpOptionRequest` and `request.buffer` is writable.
pub(crate) unsafe fn attempt_recv_stamped(
    request: &mut Request,
    n: &mut NetworkRequest,
) -> Option<Outcome> {
    unsafe {
        let sockets = &mut *n.sockets;
        let key = request.handle;
        let Some(stamps) = sockets
            .tcp_options(key)
            .and_then(|opts| opts.stamps)
            .filter(|stamps| stamps.mask.rx)
        else {
            return Some(other_code(libc::EINVAL as u32));
        };
        let req = &*request.path.cast::<TcpOptionRequest>();
        let write_stamp = |stamp| {
            if !req.rx_stamp_out.is_null() {
                req.rx_stamp_out.write(RxStampAbi::encode(stamp));
            }
        };
        let b = &mut request.buffer;
        if b.len >= b.capacity {
            write_stamp(None);
            return Some(Outcome::default());
        }
        if sockets.ended(key) && !sockets.reset(key) {
            write_stamp(None);
            return Some(Outcome::default());
        }
        let spare = std::slice::from_raw_parts_mut(b.data.add(b.len), b.capacity - b.len);
        match sockets.recv_stamped(key, spare, stamps.domain) {
            Ok((0, _)) if sockets.reset(key) => {
                write_stamp(None);
                Some(signal(5))
            }
            Ok((0, _)) => {
                sockets.mark_ended(key);
                write_stamp(None);
                Some(Outcome::default())
            }
            Ok((count, stamp)) => {
                b.len += count;
                if b.len < b.capacity {
                    sockets.mark_read_drained(key);
                }
                write_stamp(stamp);
                Some(Outcome {
                    value: count as u64,
                    ..Outcome::default()
                })
            }
            Err(libc::EAGAIN) if !sockets.reset(key) => {
                sockets.mark_read_drained(key);
                None
            }
            Err(e)
                if matches!(e, libc::ECONNRESET | libc::EPIPE | libc::ETIMEDOUT)
                    || (matches!(e, libc::ENOTCONN | libc::EAGAIN) && sockets.reset(key)) =>
            {
                sockets.mark_reset(key);
                write_stamp(None);
                Some(signal(5))
            }
            Err(e) => {
                write_stamp(None);
                Some(error(e))
            }
        }
    }
}
