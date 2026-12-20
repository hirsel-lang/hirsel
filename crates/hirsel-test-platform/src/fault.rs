use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

pub mod disk;
mod fixture;
#[path = "host/wire_fault.rs"]
mod wire;
pub use fixture::{FIXTURE_FLAG, Fixture};
pub use wire::Wire;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub device: u64,
    pub inode: u64,
}

const VERSION: [u8; 4] = *b"HFL1";
pub const CONTROLLER_FLAG: &str = "--hirsel-fault-controller";
pub const INSTALL_FD: RawFd = 17;
pub const INSTALL_FLAG: &str = "--hirsel-fault-install=";
pub const INSTALL_REPLY_LIMIT: usize = 44;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Point {
    InstallBeforeClaim = 1,
    InstallClosedBeforeReply = 2,
    ExtractBefore = 4,
    ExtractAfter = 5,
    PublishBefore = 6,
    PublishAfter = 7,
    CommitBefore = 8,
    CommitAfter = 9,
    ArchiveRenamed = 10,
    WireAccept = 11,
    WireOutcome = 12,
    RuntimeStartup = 14,
}

impl Point {
    fn decode(tag: u8) -> io::Result<Self> {
        Ok(match tag {
            1 => Self::InstallBeforeClaim,
            2 => Self::InstallClosedBeforeReply,
            4 => Self::ExtractBefore,
            5 => Self::ExtractAfter,
            6 => Self::PublishBefore,
            7 => Self::PublishAfter,
            8 => Self::CommitBefore,
            9 => Self::CommitAfter,
            10 => Self::ArchiveRenamed,
            11 => Self::WireAccept,
            12 => Self::WireOutcome,
            14 => Self::RuntimeStartup,
            _ => return Err(invalid()),
        })
    }

    pub fn role(self) -> Role {
        match self {
            Self::InstallBeforeClaim | Self::InstallClosedBeforeReply => Role::Installer,
            Self::WireAccept | Self::WireOutcome => Role::Wire,
            Self::RuntimeStartup => Role::Runtime,
            _ => Role::Distribution,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Role {
    Dev = 1,
    Installer = 2,
    Distribution = 3,
    Wire = 5,
    Runtime = 7,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Action {
    Hold = 1,
    Exit = 2,
    Kill = 3,
    NoSpace = 4,
    CrossDevice = 5,
    Io = 6,
    Access = 7,
    Pause = 8,
    SmallSendBuffer = 11,
    BrokenPipe = 12,
    StartFixture = 15,
}

impl Action {
    fn decode(point: Point, tag: u8) -> io::Result<Self> {
        use Point::*;
        Ok(match (point, tag) {
            (InstallBeforeClaim | InstallClosedBeforeReply, 1) => Self::Hold,
            (InstallBeforeClaim | InstallClosedBeforeReply, 2) => Self::Exit,
            (
                ExtractBefore | ExtractAfter | PublishBefore | PublishAfter | CommitBefore
                | CommitAfter | ArchiveRenamed,
                3,
            ) => Self::Kill,
            (ExtractBefore | PublishBefore | CommitBefore, 4) => Self::NoSpace,
            (ExtractBefore | PublishBefore | CommitBefore, 5) => Self::CrossDevice,
            (ExtractBefore | PublishBefore | CommitBefore, 6) => Self::Io,
            (ExtractBefore | PublishBefore | CommitBefore, 7) => Self::Access,
            (ExtractAfter, 8) => Self::Pause,
            (WireAccept, 11) => Self::SmallSendBuffer,
            (WireOutcome, 12) => Self::BrokenPipe,
            (RuntimeStartup, 15) => Self::StartFixture,
            _ => return Err(invalid()),
        })
    }

    fn apply(self) -> io::Result<()> {
        let errno = match self {
            Self::Hold | Self::Pause | Self::SmallSendBuffer | Self::StartFixture => {
                return Err(invalid());
            }
            Self::Exit => std::process::exit(121),
            Self::Kill => {
                // SAFETY: this is the current fault-law subject, which owns the process.
                unsafe { libc::raise(libc::SIGKILL) };
                std::process::exit(122);
            }
            Self::NoSpace => libc::ENOSPC,
            Self::CrossDevice => libc::EXDEV,
            Self::Io => libc::EIO,
            Self::Access => libc::EACCES,
            Self::BrokenPipe => libc::EPIPE,
        };
        Err(io::Error::from_raw_os_error(errno))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan {
    pub invocation: u64,
    pub point: Point,
    pub action: Action,
    pub occurrence: u16,
}

impl Plan {
    pub fn send(self, mut socket: &UnixStream) -> io::Result<()> {
        self.encode(&mut socket)
    }

    fn encode(self, out: &mut impl Write) -> io::Result<()> {
        let mut bytes = [0; 16];
        bytes[..4].copy_from_slice(&VERSION);
        bytes[4..12].copy_from_slice(&self.invocation.to_le_bytes());
        bytes[12] = self.point as u8;
        bytes[13] = self.action as u8;
        bytes[14..16].copy_from_slice(&self.occurrence.to_le_bytes());
        Self::decode(bytes)?;
        out.write_all(&bytes)
    }

    fn receive(mut socket: &UnixStream) -> io::Result<Self> {
        let mut bytes = [0; 16];
        socket.read_exact(&mut bytes)?;
        Self::decode(bytes)
    }

    fn decode(bytes: [u8; 16]) -> io::Result<Self> {
        let [
            v0,
            v1,
            v2,
            v3,
            i0,
            i1,
            i2,
            i3,
            i4,
            i5,
            i6,
            i7,
            point,
            action,
            n0,
            n1,
        ] = bytes;
        let invocation = u64::from_le_bytes([i0, i1, i2, i3, i4, i5, i6, i7]);
        let occurrence = u16::from_le_bytes([n0, n1]);
        if [v0, v1, v2, v3] != VERSION || invocation == 0 || !(1..=16).contains(&occurrence) {
            return Err(invalid());
        }
        let point = Point::decode(point)?;
        if matches!(point, Point::WireAccept | Point::RuntimeStartup) && occurrence != 1 {
            return Err(invalid());
        }
        Ok(Self {
            invocation,
            point,
            action: Action::decode(point, action)?,
            occurrence,
        })
    }
}

/// Adopt a descriptor designated by the caller before any subordinate launch.
///
/// # Safety
/// The descriptor must come from this process's inherited descriptor table.
/// No other owner may adopt it or access it concurrently.
pub unsafe fn inherit(fd: RawFd) -> io::Result<UnixStream> {
    if fd < 3 {
        return Err(invalid());
    }
    // SAFETY: the caller designates an inherited, unowned descriptor.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor exists and is transferred by the caller.
    let socket = unsafe { UnixStream::from_raw_fd(fd) };
    if !socket.peer_addr()?.is_unnamed() || !socket.local_addr()?.is_unnamed() {
        return Err(invalid());
    }
    // SAFETY: the socket now owns this descriptor.
    if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(socket)
}

pub struct Armed {
    socket: UnixStream,
    plan: Plan,
    seen: u16,
}

pub struct Controller {
    socket: UnixStream,
}

impl Controller {
    pub fn probe_release_installer(
        plan: Plan,
        scope: InstallScope,
        timeout: Duration,
        mut command: Command,
    ) -> io::Result<(Self, std::process::Child)> {
        let (mut socket, peer) = UnixStream::pair()?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        scope.delegate(plan, &mut socket)?;
        let fd = peer.as_raw_fd();
        // SAFETY: the child owns the forked copy. fcntl is safe between fork and exec.
        unsafe {
            command.pre_exec(move || {
                if fd != INSTALL_FD && libc::dup2(fd, INSTALL_FD) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::fcntl(INSTALL_FD, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok((Self { socket }, command.spawn()?))
    }

    pub fn refused(&self) -> io::Result<()> {
        match (&self.socket).read(&mut [0]) {
            Ok(0) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::ConnectionReset => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(invalid()),
        }
    }
}

impl Armed {
    pub fn receive(socket: UnixStream, allow: impl FnOnce(Role) -> bool) -> io::Result<Self> {
        let plan = Plan::receive(&socket)?;
        if !allow(plan.point.role()) {
            return Err(invalid());
        }
        (&socket).write_all(&[0])?;
        Ok(Self {
            socket,
            plan,
            seen: 0,
        })
    }

    /// Whether this occurrence of `point` is the planned one, announced to the controller.
    fn reached(&mut self, point: Point) -> io::Result<bool> {
        if point != self.plan.point || self.seen >= self.plan.occurrence {
            return Ok(false);
        }
        self.seen += 1;
        if self.seen != self.plan.occurrence {
            return Ok(false);
        }
        (&self.socket).write_all(&[1, point.role() as u8])?;
        self.plan.send(&self.socket)?;
        Ok(true)
    }

    pub fn hit(&mut self, point: Point) -> io::Result<()> {
        if !self.reached(point)? {
            return Ok(());
        }
        if self.plan.action == Action::Pause {
            let mut resume = [0];
            (&self.socket).read_exact(&mut resume)?;
            return if resume == [1] {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if self.plan.action == Action::Hold {
            let _ = (&self.socket).read_exact(&mut [0]);
            std::process::exit(122);
        }
        self.plan.action.apply()
    }

    pub(crate) fn require_controller(&self) -> io::Result<()> {
        let mut peer = self.socket.try_clone()?;
        peer.set_read_timeout(None)?;
        std::thread::Builder::new()
            .name("hirsel-fault-controller".into())
            .spawn(move || {
                // Any message, read failure or EOF means controller custody is lost.
                let _ = peer.read_exact(&mut [0]);
                std::process::exit(122);
            })?;
        Ok(())
    }

    pub(crate) fn report(&self, detail: &[u8]) -> io::Result<()> {
        let mut bytes = [0; 39];
        let mut out = bytes.as_mut_slice();
        out.write_all(&[1, self.plan.point.role() as u8])?;
        self.plan.encode(&mut out)?;
        out.write_all(detail)?;
        (&self.socket).write_all(&bytes[..18 + detail.len()])
    }

    pub fn install_pair(&self, scope: InstallScope) -> io::Result<(UnixStream, UnixStream)> {
        let (mut supervisor, installer) = UnixStream::pair()?;
        let wait = Some(std::time::Duration::from_secs(300));
        supervisor.set_read_timeout(wait)?;
        supervisor.set_write_timeout(wait)?;
        scope.delegate(self.plan, &mut supervisor)?;
        Ok((supervisor, installer))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InstallScope {
    pub image: [u8; 32],
    pub store: (u64, u64),
    pub attempt: u64,
}

impl InstallScope {
    fn delegate(self, plan: Plan, socket: &mut UnixStream) -> io::Result<()> {
        if plan.point.role() != Role::Installer || plan.invocation == 0 || self.attempt == 0 {
            return Err(invalid());
        }
        socket.write_all(&[plan.point as u8])?;
        socket.write_all(&plan.invocation.to_le_bytes())?;
        socket.write_all(&self.encode())
    }

    fn encode(self) -> [u8; 56] {
        let mut bytes = [0; 56];
        bytes[..32].copy_from_slice(&self.image);
        bytes[32..40].copy_from_slice(&self.store.0.to_le_bytes());
        bytes[40..48].copy_from_slice(&self.store.1.to_le_bytes());
        bytes[48..].copy_from_slice(&self.attempt.to_le_bytes());
        bytes
    }

    fn receive(mut stream: &UnixStream) -> io::Result<Self> {
        let mut image = [0; 32];
        stream.read_exact(&mut image)?;
        let hi = read_u64(stream)?;
        let lo = read_u64(stream)?;
        let attempt = read_u64(stream)?;
        Ok(Self {
            image,
            store: (hi, lo),
            attempt,
        })
    }
}

pub struct Installer {
    socket: UnixStream,
    point: Point,
}

impl Installer {
    pub fn receive(mut socket: UnixStream, expected: InstallScope) -> io::Result<Self> {
        let wait = Some(std::time::Duration::from_secs(300));
        socket.set_read_timeout(wait)?;
        socket.set_write_timeout(wait)?;
        let mut tag = [0];
        socket.read_exact(&mut tag)?;
        let point = Point::decode(tag[0])?;
        let invocation = read_u64(&socket)?;
        let scope = InstallScope::receive(&socket)?;
        if point.role() != Role::Installer
            || scope != expected
            || invocation == 0
            || scope.attempt == 0
        {
            return Err(invalid());
        }
        socket.write_all(&invocation.to_le_bytes())?;
        Ok(Self { socket, point })
    }

    pub fn report(&self, point: Point, payload: &[u8]) -> io::Result<()> {
        if point != self.point || payload.len() > INSTALL_REPLY_LIMIT {
            return Ok(());
        }
        let mut socket = &self.socket;
        let mut decision = [0];
        let answer = socket
            .write_all(&[point as u8, payload.len() as u8])
            .and_then(|()| socket.write_all(payload))
            .and_then(|()| socket.read_exact(&mut decision));
        if answer.is_err() {
            std::process::exit(122);
        }
        if decision[0] == 0 {
            return Ok(());
        }
        Action::decode(point, decision[0])?.apply()
    }
}

fn read_u64(mut stream: &UnixStream) -> io::Result<u64> {
    let mut bytes = [0; 8];
    stream.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid fault-law message")
}
