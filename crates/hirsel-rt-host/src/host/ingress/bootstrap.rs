//! The receiver: the runtime of the ingress child, or of the Telemetry Unit, verifies
//! its launcher and answers the challenge before any worker or guest code runs.
use hirsel_core_net::ingress::{
    CHALLENGE, CHALLENGE_LEN, CONFIRM, CONTROL_FD, EDGE_HTTP_FD, EDGE_HTTPS_FD, EDGE_QUIC_FD,
    INGRESS_ENV, JOURNAL_CONTROL_FD, JOURNAL_ENV, RIGHTS_FD, TELEMETRY_ENV, VERSION, challenge,
    ingress_designation, journal_designation, refusal, rights,
};
use std::{
    io,
    os::fd::{AsRawFd, OwnedFd},
    os::unix::net::{UnixDatagram, UnixStream},
    sync::Mutex,
};

pub struct Receiver {
    socket: UnixDatagram,
    nonce: [u8; 16],
    journal: bool,
    control: Option<OwnedFd>,
    latest: Option<u64>,
    place: Option<(u64, UnixStream)>,
    object: Option<(u64, UnixStream)>,
    /// The code link of the latest fork transfer, taken after its place link.
    fork_code: Option<(u64, UnixStream)>,
    /// The shared 443 (TCP), 80 (TCP) and 443 (UDP) edge descriptors, each taken once.
    edge: [Option<OwnedFd>; 3],
}

static FLEET_UDP: Mutex<Option<OwnedFd>> = Mutex::new(None);

static FLEET_STREAM: Mutex<Option<OwnedFd>> = Mutex::new(None);

static RECEIVER: Mutex<Option<Receiver>> = Mutex::new(None);

impl Receiver {
    pub fn connected(socket: UnixDatagram, nonce: [u8; 16]) -> Self {
        Self {
            socket,
            nonce,
            journal: false,
            control: None,
            latest: None,
            place: None,
            object: None,
            fork_code: None,
            edge: [None, None, None],
        }
    }

    /// Role 0 is the control session, role 1 the listener of a transfer newer than every
    /// earlier one (none for a group with no listener, whose stream it still receives) or
    /// the data stream of a journal slot transfer, role 2 the Place stream (or journal
    /// control stream) that arrived with that transfer, role 3 the shared TCP
    /// listener for 443 (`transfer` 0) or 80 (`transfer` 1) or the journal object-link
    /// stream that arrived with that transfer, and role 4 the shared UDP
    /// socket for 443 (`transfer` 0). On a journal receiver role 5 is the place link of a
    /// fork transfer newer than every earlier transfer, and role 6 the code link that
    /// arrived with it. Role 7 is the Fleet route stream of a nonzero transfer newer than
    /// every earlier one. Each is taken once. A datagram for any other receiver or
    /// transfer is consumed and closed.
    pub fn take(&mut self, transfer: u64, role: u64) -> Option<OwnedFd> {
        if self.journal {
            return match role {
                0 => self.control.take(),
                1 => {
                    if self.latest.is_some_and(|last| transfer <= last) {
                        return None;
                    }
                    self.place = None;
                    self.object = None;
                    let (data, control, object) =
                        receive_journal_slot(&self.socket, self.nonce, transfer).ok()?;
                    self.latest = Some(transfer);
                    self.place = Some((transfer, control));
                    self.object = Some((transfer, object));
                    Some(data.into())
                }
                2 => match self.place.take() {
                    Some((held, stream)) if held == transfer => Some(stream.into()),
                    _ => None,
                },
                3 => match self.object.take() {
                    Some((held, stream)) if held == transfer => Some(stream.into()),
                    _ => None,
                },
                5 => {
                    if self.latest.is_some_and(|last| transfer <= last) {
                        return None;
                    }
                    self.fork_code = None;
                    let (place, code) =
                        receive_fork_links(&self.socket, self.nonce, transfer).ok()?;
                    self.latest = Some(transfer);
                    self.fork_code = code.map(|code| (transfer, code));
                    Some(place.into())
                }
                6 => match self.fork_code.take() {
                    Some((held, stream)) if held == transfer => Some(stream.into()),
                    _ => None,
                },
                _ => None,
            };
        }
        match role {
            0 => self.control.take(),
            1 => {
                if self.latest.is_some_and(|last| transfer <= last) {
                    return None;
                }
                self.place = None;
                let (listener, stream) =
                    super::receive_attachment(&self.socket, self.nonce, transfer).ok()?;
                if let Some(listener) = &listener {
                    listener.set_nonblocking(true).ok()?;
                }
                stream.set_nonblocking(true).ok()?;
                self.latest = Some(transfer);
                self.place = Some((transfer, stream));
                listener.map(Into::into)
            }
            2 => match self.place.take() {
                Some((held, stream)) if held == transfer => Some(stream.into()),
                _ => None,
            },
            3 => (transfer < 2)
                .then(|| self.edge[transfer as usize].take())
                .flatten(),
            4 => (transfer == 0).then(|| self.edge[2].take()).flatten(),
            7 => {
                if transfer == 0 || self.latest.is_some_and(|last| transfer <= last) {
                    return None;
                }
                let stream = receive_route_stream(&self.socket, self.nonce, transfer).ok()?;
                self.latest = Some(transfer);
                Some(stream.into())
            }
            _ => None,
        }
    }

    /// The sink region the launcher transferred under `transfer` for the Telemetry
    /// Unit's `Attach`: one descriptor, or the datagram is refused and its rights closed.
    pub(super) fn region(&self, transfer: u64) -> io::Result<OwnedFd> {
        let mut rights = rights::expect(
            &self.socket,
            &hirsel_core_net::ingress::attach_record(self.nonce, transfer),
        )?;
        match (rights.pop(), rights.is_empty()) {
            (Some(fd), true) => Ok(fd),
            _ => Err(refusal()),
        }
    }

    /// Verify the exclusively inherited datagram slot and answer the launcher's challenge.
    pub(super) fn verify(slot: OwnedFd) -> io::Result<Self> {
        let fd = slot.as_raw_fd();
        if hirsel_rt_kernel::host::sys::socket_domain(fd)? != libc::AF_UNIX
            || rights::option(&slot, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_DGRAM
        {
            return Err(refusal());
        }
        let socket = UnixDatagram::from(slot);
        if !socket.local_addr()?.is_unnamed() || !socket.peer_addr()?.is_unnamed() {
            return Err(refusal());
        }
        // SAFETY: these identity queries have no inputs or failure modes.
        let (parent, uid) = unsafe { (libc::getppid(), libc::geteuid()) };
        if !launcher_peer(&socket, parent, uid)? {
            return Err(refusal());
        }
        let mut record = [0; CHALLENGE_LEN];
        let (len, delivered) = rights::receive(&socket, &mut record)?;
        let pid = std::process::id();
        if !delivered.is_empty()
            || len != record.len()
            || record[..2] != [VERSION, CHALLENGE]
            || record[2..6] != pid.to_le_bytes()
        {
            return Err(refusal());
        }
        #[expect(
            clippy::unwrap_used,
            reason = "the fixed-size record's nonce follows its six-byte header"
        )]
        let nonce = record[6..].try_into().unwrap();
        rights::send(&socket, &challenge(CONFIRM, pid, nonce), &[])?;
        socket.set_nonblocking(true)?;
        Ok(Self::connected(socket, nonce))
    }
}

/// Runs once before any worker or guest code. Without the launcher's designation, as
/// the ingress or as the Telemetry Unit, every later right is absent. Both
/// designations at once refuse the start. The Unit's control session is served by a
/// host thread ([`super::unit`]); the ingress's is a right its guest takes.
/// # Safety
/// No other thread exists, and the launcher transferred the designated descriptors.
pub unsafe fn bootstrap() -> io::Result<()> {
    use hirsel_core_net::ingress::{
        FLEET_STREAM_ENV, FLEET_STREAM_FD, FLEET_UDP_ENV, FLEET_UDP_FD,
    };
    let names = [INGRESS_ENV, TELEMETRY_ENV, FLEET_UDP_ENV, JOURNAL_ENV];
    let designated = names.map(std::env::var_os);
    let stream = std::env::var_os(FLEET_STREAM_ENV);
    for name in names.into_iter().chain([FLEET_STREAM_ENV]) {
        // SAFETY: the environment is read before any other thread starts.
        unsafe { std::env::remove_var(name) };
    }
    let (value, unit) = match designated {
        [None, None, udp, None] => {
            // SAFETY: getppid has no preconditions.
            let parent = unsafe { libc::getppid() };
            if [&udp, &stream]
                .into_iter()
                .flatten()
                .any(|pid| pid.to_str().and_then(|s| s.parse::<i32>().ok()) != Some(parent))
            {
                return Err(refusal());
            }
            if udp.is_some() {
                *FLEET_UDP
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(shared_udp(crate::entry::take_inherited(FLEET_UDP_FD)?)?);
            }
            if stream.is_some() {
                *FLEET_STREAM
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(checked_stream(crate::entry::take_inherited(FLEET_STREAM_FD)?)?.into());
            }
            return Ok(());
        }
        _ if stream.is_some() => return Err(refusal()),
        [None, None, None, Some(value)] => {
            // SAFETY: getppid has no failure.
            let parent = unsafe { libc::getppid() };
            if value.to_str() != Some(&journal_designation(parent)) {
                return Err(refusal());
            }
            let slot = crate::entry::take_inherited(RIGHTS_FD)?;
            let control = crate::entry::take_inherited(JOURNAL_CONTROL_FD)?;
            if hirsel_rt_kernel::host::sys::socket_domain(control.as_raw_fd())? != libc::AF_UNIX
                || rights::option(&control, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_STREAM
            {
                return Err(refusal());
            }
            UnixStream::from(control.try_clone()?).set_nonblocking(true)?;
            let mut receiver = Receiver::verify(slot)?;
            receiver.journal = true;
            receiver.control = Some(control);
            *RECEIVER
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(receiver);
            return Ok(());
        }
        [Some(value), None, None, None] => (value, false),
        [None, Some(value), None, None] => (value, true),
        _ => return Err(refusal()),
    };
    // SAFETY: getppid has no failure.
    let parent = unsafe { libc::getppid() };
    // The Unit's designation has the ingress's form without the edge listeners. An edge
    // has port 80, and 443 too unless TLS ends upstream.
    let edges: &[Option<bool>] = if unit {
        &[None]
    } else {
        &[Some(true), Some(false), None]
    };
    let Some(edge) = edges
        .iter()
        .copied()
        .find(|edge| value.to_str() == Some(&ingress_designation(parent, *edge)))
    else {
        return Err(refusal());
    };
    let slot = crate::entry::take_inherited(RIGHTS_FD)?;
    let control = crate::entry::take_inherited(CONTROL_FD)?;
    if hirsel_rt_kernel::host::sys::socket_domain(control.as_raw_fd())? != libc::AF_UNIX
        || rights::option(&control, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_STREAM
    {
        return Err(refusal());
    }
    if unit {
        return super::unit::start(Receiver::verify(slot)?, control);
    }
    UnixStream::from(control.try_clone()?).set_nonblocking(true)?;
    let edge = match edge {
        Some(https) => [
            https
                .then(|| shared_listener(crate::entry::take_inherited(EDGE_HTTPS_FD)?))
                .transpose()?,
            Some(shared_listener(crate::entry::take_inherited(
                EDGE_HTTP_FD,
            )?)?),
            https
                .then(|| shared_udp(crate::entry::take_inherited(EDGE_QUIC_FD)?))
                .transpose()?,
        ],
        None => [None, None, None],
    };
    let mut receiver = Receiver::verify(slot)?;
    receiver.control = Some(control);
    receiver.edge = edge;
    *RECEIVER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(receiver);
    Ok(())
}

/// A listening TCP socket, made non-blocking. Anything else ends the start.
pub(super) fn shared_listener(fd: OwnedFd) -> io::Result<OwnedFd> {
    let domain = hirsel_rt_kernel::host::sys::socket_domain(fd.as_raw_fd())?;
    if !matches!(domain, libc::AF_INET | libc::AF_INET6)
        || rights::option(&fd, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_STREAM
        || !hirsel_rt_kernel::host::sys::listening(fd.as_raw_fd())?
    {
        return Err(refusal());
    }
    std::net::TcpListener::from(fd.try_clone()?).set_nonblocking(true)?;
    Ok(fd)
}

/// A bound, unconnected UDP socket, made non-blocking. Anything else ends the start.
pub fn shared_udp(fd: OwnedFd) -> io::Result<OwnedFd> {
    let domain = hirsel_rt_kernel::host::sys::socket_domain(fd.as_raw_fd())?;
    if !matches!(domain, libc::AF_INET | libc::AF_INET6)
        || rights::option(&fd, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_DGRAM
    {
        return Err(refusal());
    }
    if let Some(protocol) = hirsel_rt_kernel::host::sys::PROTOCOL
        && rights::option(&fd, libc::SOL_SOCKET, protocol)? != libc::IPPROTO_UDP
    {
        return Err(refusal());
    }
    let udp = std::net::UdpSocket::from(fd.try_clone()?);
    if udp.local_addr()?.port() == 0 {
        return Err(refusal());
    }
    match udp.peer_addr() {
        Err(error) if error.kind() == io::ErrorKind::NotConnected => (),
        Err(error) => return Err(error),
        Ok(_) => return Err(refusal()),
    }
    udp.set_nonblocking(true)?;
    Ok(fd)
}

/// The launcher right of `role` and `transfer`, taken once: the ingress roles of
/// [`Receiver::take`], the link helper's UDP socket (role 4, transfer 1) and the inherited
/// end of the Fleet route stream (role 7, transfer 0).
pub fn take_right(transfer: u64, role: u64) -> Option<OwnedFd> {
    let inherited = match (role, transfer) {
        (4, 1) => Some(&FLEET_UDP),
        (7, 0) => Some(&FLEET_STREAM),
        _ => None,
    };
    if let Some(slot) = inherited {
        return slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
    RECEIVER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()?
        .take(transfer, role)
}

// The descriptors of `transfer`. The launcher sends transfers in increasing order, and an
// offer the Catalog dropped before this helper took it (a refused fork transfer) leaves its
// datagram queued: each older datagram is consumed and closed on the way. Any other
// datagram refuses the take.
fn receive_transfer(
    socket: &UnixDatagram,
    receiver: [u8; 16],
    transfer: u64,
) -> io::Result<Vec<OwnedFd>> {
    use hirsel_core_net::ingress::{ATTACH_LEN, attach_record};
    let wanted = attach_record(receiver, transfer);
    loop {
        let mut record = [0; ATTACH_LEN];
        let (count, delivered) = rights::receive(socket, &mut record)?;
        if count != ATTACH_LEN || record[..18] != wanted[..18] {
            return Err(refusal());
        }
        let mut number = [0; 8];
        number.copy_from_slice(&record[18..]);
        match u64::from_le_bytes(number).cmp(&transfer) {
            std::cmp::Ordering::Less => drop(delivered),
            std::cmp::Ordering::Equal => return Ok(delivered),
            std::cmp::Ordering::Greater => return Err(refusal()),
        }
    }
}

// A fork transfer: the place link, and for a reader or founder plan the code link.
fn receive_fork_links(
    socket: &UnixDatagram,
    receiver: [u8; 16],
    transfer: u64,
) -> io::Result<(UnixStream, Option<UnixStream>)> {
    let delivered = receive_transfer(socket, receiver, transfer)?;
    let mut links = delivered.into_iter().map(checked_stream);
    match (links.next(), links.next(), links.next()) {
        (Some(place), code, None) => Ok((place?, code.transpose()?)),
        _ => Err(refusal()),
    }
}

fn receive_journal_slot(
    socket: &UnixDatagram,
    receiver: [u8; 16],
    transfer: u64,
) -> io::Result<(UnixStream, UnixStream, UnixStream)> {
    let delivered = receive_transfer(socket, receiver, transfer)?;
    let Ok([data, control, object]) = <[OwnedFd; 3]>::try_from(delivered) else {
        return Err(refusal());
    };
    Ok((
        checked_stream(data)?,
        checked_stream(control)?,
        checked_stream(object)?,
    ))
}

// The one stream of Fleet route transfer `transfer`. Any other datagram refuses the take.
fn receive_route_stream(
    socket: &UnixDatagram,
    receiver: [u8; 16],
    transfer: u64,
) -> io::Result<UnixStream> {
    let record = hirsel_core_net::ingress::attach_record(receiver, transfer);
    let mut rights = rights::expect(socket, &record)?;
    match (rights.pop(), rights.is_empty()) {
        (Some(stream), true) => checked_stream(stream),
        _ => Err(refusal()),
    }
}

// A transferred stream is a connected, unnamed, non-listening Unix stream.
fn checked_stream(fd: OwnedFd) -> io::Result<UnixStream> {
    if hirsel_rt_kernel::host::sys::socket_domain(fd.as_raw_fd())? != libc::AF_UNIX
        || rights::option(&fd, libc::SOL_SOCKET, libc::SO_TYPE)? != libc::SOCK_STREAM
        || hirsel_rt_kernel::host::sys::listening(fd.as_raw_fd())?
    {
        return Err(refusal());
    }
    let stream = UnixStream::from(fd);
    if !stream.local_addr()?.is_unnamed() || !stream.peer_addr()?.is_unnamed() {
        return Err(refusal());
    }
    stream.set_nonblocking(true)?;
    Ok(stream)
}

#[cfg(target_os = "linux")]
fn launcher_peer(socket: &UnixDatagram, parent: i32, uid: u32) -> io::Result<bool> {
    // SAFETY: getsockopt writes one ucred to the supplied buffer.
    unsafe {
        let mut peer: libc::ucred = std::mem::zeroed();
        let mut len = std::mem::size_of_val(&peer) as libc::socklen_t;
        if libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &mut len,
        ) < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(peer.pid == parent && peer.uid == uid)
    }
}

#[cfg(target_os = "macos")]
fn launcher_peer(socket: &UnixDatagram, parent: i32, uid: u32) -> io::Result<bool> {
    const SOL_LOCAL: i32 = 0;
    const LOCAL_PEERPID: i32 = 0x002;
    if rights::option(socket, SOL_LOCAL, LOCAL_PEERPID)? != parent {
        return Ok(false);
    }
    // XNU only records LOCAL_PEERCRED for stream socket pairs. Read the
    // kernel's effective UID of the connected peer PID while it is our parent.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    // SAFETY: proc_pidinfo writes at most size bytes into this output record.
    let filled = unsafe {
        libc::proc_pidinfo(
            parent,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if filled != size {
        return Err(io::Error::other(
            "cannot verify Front launcher's effective UID",
        ));
    }
    // SAFETY: getppid reads the current parent. Reparenting fences a reused PID.
    Ok(
        info.pbi_pid == parent as u32
            && info.pbi_uid == uid
            && unsafe { libc::getppid() } == parent,
    )
}
