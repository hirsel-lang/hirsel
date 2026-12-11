//! World-level simulated host provider hook types and dispatch wrappers (P1 Slice S3).
//!
//! Compiled strictly under `#[cfg(feature = "sim-world")]`.

use super::{SimObjectId, active::current_hooks};
use crate::{
    provider::{IoError, Outcome, Request, Step},
    units::Ready,
};

/// Plain-data network address crossing the `sim_hooks` vtable boundary (Slice S3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimNetAddr {
    /// `0` = IPv4 (`lo as u32`), `1` = IPv6 (`(hi << 64) | lo`).
    pub family: u8,
    pub hi: u64,
    pub lo: u64,
    pub port: u16,
}

impl From<std::net::SocketAddr> for SimNetAddr {
    fn from(addr: std::net::SocketAddr) -> Self {
        match addr.ip() {
            std::net::IpAddr::V4(ip) => Self {
                family: 0,
                hi: 0,
                lo: u64::from(u32::from(ip)),
                port: addr.port(),
            },
            std::net::IpAddr::V6(ip) => {
                let bits = u128::from(ip);
                Self {
                    family: 1,
                    hi: (bits >> 64) as u64,
                    lo: bits as u64,
                    port: addr.port(),
                }
            }
        }
    }
}

impl From<SimNetAddr> for std::net::SocketAddr {
    fn from(addr: SimNetAddr) -> Self {
        let ip = if addr.family == 0 {
            std::net::IpAddr::V4(std::net::Ipv4Addr::from(addr.lo as u32))
        } else {
            std::net::IpAddr::V6(std::net::Ipv6Addr::from(
                (u128::from(addr.hi) << 64) | u128::from(addr.lo),
            ))
        };
        Self::new(ip, addr.port)
    }
}

/// One outgoing UDP datagram descriptor crossing `sim_hooks` (Slice S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimUdpTxDesc {
    pub to: SimNetAddr,
    pub offset: usize,
    pub len: usize,
    pub ecn: u8,
}

/// One received UDP datagram descriptor crossing `sim_hooks` (Slice S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimUdpRxDesc {
    pub peer: SimNetAddr,
    pub offset: usize,
    pub len: u64,
    pub appended: usize,
    pub ecn: u8,
}

/// UDP socket/group creation parameters crossing `sim_hooks` (Slice S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimUdpCreateOpts {
    pub endpoint: SimNetAddr,
    pub bind: bool,
    pub slots: u32,
    pub slot_bytes: u32,
    pub recv_bytes: u32,
    pub send_bytes: u32,
    pub members: u16,
    pub steer_quic: bool,
}

#[inline(always)]
pub fn net_listen(addr: SimNetAddr, backlog: u16) -> Result<(SimObjectId, SimNetAddr), IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_listen)(addr, backlog),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_connect(addr: SimNetAddr, public: bool) -> Result<(SimObjectId, SimNetAddr), IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_connect)(addr, public),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_accept(
    id: SimObjectId,
    token: u64,
) -> Result<Option<(SimObjectId, SimNetAddr)>, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_accept)(id, token),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_recv_ready(id: SimObjectId, token: u64) -> Result<bool, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_recv_ready)(id, token),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_recv(id: SimObjectId, buf: &mut [u8], token: u64) -> Result<Option<usize>, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_recv)(id, buf, token),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_send(
    id: SimObjectId,
    prefix: &[u8],
    tail: &[u8],
    token: u64,
) -> Result<Option<usize>, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_send)(id, prefix, tail, token),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_local_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_local_addr)(id),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_peer_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_peer_addr)(id),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn net_resolve(hostname: &str, max_addrs: usize) -> Result<Vec<SimNetAddr>, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_resolve)(hostname, max_addrs),
        None => Err(IoError { tag: 1, code: 0 }),
    }
}

#[inline(always)]
pub fn net_abort(id: SimObjectId, token: u64) {
    if let Some(hooks) = current_hooks() {
        (hooks.net_abort)(id, token);
    }
}

#[inline(always)]
pub fn net_release(id: SimObjectId, part: u8) {
    if let Some(hooks) = current_hooks() {
        (hooks.net_release)(id, part);
    }
}

#[inline(always)]
pub fn net_detach(id: SimObjectId) {
    if let Some(hooks) = current_hooks() {
        (hooks.net_detach)(id);
    }
}

#[inline(always)]
pub fn net_attach(id: SimObjectId, local_key: u64) -> Ready {
    match current_hooks() {
        Some(hooks) => (hooks.net_attach)(id, local_key),
        None => Ready::EMPTY,
    }
}

#[inline(always)]
pub fn net_control(root: &str, path: &str) -> Result<bool, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.net_control)(root, path),
        None => Err(IoError { tag: 1, code: 0 }),
    }
}

#[inline(always)]
pub fn udp_create(opts: SimUdpCreateOpts) -> Result<(Vec<SimObjectId>, SimNetAddr), IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.udp_create)(opts),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn udp_local_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.udp_local_addr)(id),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn udp_send(id: SimObjectId, data: &[u8], packets: &[SimUdpTxDesc]) -> Result<usize, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.udp_send)(id, data, packets),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn udp_recv(
    id: SimObjectId,
    out_bytes: &mut [u8],
    max_packets: usize,
    waits: bool,
    token: u64,
) -> Result<Option<(usize, Vec<SimUdpRxDesc>)>, IoError> {
    match current_hooks() {
        Some(hooks) => (hooks.udp_recv)(id, out_bytes, max_packets, waits, token),
        None => Err(IoError { tag: 5, code: 0 }),
    }
}

#[inline(always)]
pub fn udp_abort(id: SimObjectId, token: u64) {
    if let Some(hooks) = current_hooks() {
        (hooks.udp_abort)(id, token);
    }
}

#[inline(always)]
pub fn udp_release(id: SimObjectId) {
    if let Some(hooks) = current_hooks() {
        (hooks.udp_release)(id);
    }
}

#[inline(always)]
pub fn udp_detach(id: SimObjectId) {
    if let Some(hooks) = current_hooks() {
        (hooks.udp_detach)(id);
    }
}

#[inline(always)]
pub fn udp_attach(id: SimObjectId) {
    if let Some(hooks) = current_hooks() {
        (hooks.udp_attach)(id);
    }
}

#[inline(always)]
pub fn fs_request(request: *mut Request, token: u64) -> Step {
    match current_hooks() {
        Some(hooks) => (hooks.fs_request)(request, token),
        None => Step {
            outcome: Outcome {
                error: IoError::from_errno(libc::EIO),
                ..Outcome::default()
            },
            ..Step::default()
        },
    }
}

#[inline(always)]
pub fn fs_abort(request: *mut Request, token: u64, reason: u8) -> Outcome {
    match current_hooks() {
        Some(hooks) => (hooks.fs_abort)(request, token, reason),
        None => Outcome::default(),
    }
}
