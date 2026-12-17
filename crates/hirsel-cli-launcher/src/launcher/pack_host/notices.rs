use super::{Child, Notice, PackedError, Phase, Status, Wire, wire::StopCause};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

const NOTICE_BACKLOG: usize = 1024;

#[derive(Debug)]
pub(super) struct NoticesStalled;

impl std::fmt::Display for NoticesStalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the launcher stopped reading notices with {NOTICE_BACKLOG} queued"
        )
    }
}

impl std::error::Error for NoticesStalled {}

/// # Safety
/// At single-threaded startup the launcher transfers ownership of the socket.
pub(super) unsafe fn take_orders(fd: RawFd) -> io::Result<UnixStream> {
    // SAFETY: check the slot before borrowing it. If the launcher omitted
    // it, the generation lease may already own this number as a file.
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor stays open through the probe at startup.
    let slot = unsafe { BorrowedFd::borrow_raw(fd) };
    if hirsel_core_net::ingress::rights::option(slot, libc::SOL_SOCKET, libc::SO_TYPE)?
        != libc::SOCK_STREAM
    {
        return Err(io::Error::other("expected a stream socket"));
    }
    let stream = UnixStream::from(hirsel_rt_host::entry::take_inherited(fd)?);
    stream.peer_addr()?;
    Ok(stream)
}

pub(super) struct Board {
    queue: Option<SyncSender<Vec<u8>>>,
    stream: Arc<UnixStream>,
    reap_tx: UnixStream,
    reap_rx: Option<UnixStream>,
    stalled: bool,
    early_stop: Option<StopCause>,
    pub(super) places: BTreeMap<Child, Phase>,
    pub(super) ended: Vec<Child>,
}

impl Board {
    pub(super) fn new(notices: Arc<UnixStream>) -> io::Result<Self> {
        let (reap_rx, reap_tx) = UnixStream::pair()?;
        reap_rx.set_nonblocking(true)?;
        reap_tx.set_nonblocking(true)?;
        Ok(Self {
            queue: None,
            stream: notices,
            reap_tx,
            reap_rx: Some(reap_rx),
            stalled: false,
            early_stop: None,
            places: BTreeMap::new(),
            ended: Vec::new(),
        })
    }

    pub(super) fn take_reap_rx(&mut self) -> Option<UnixStream> {
        self.reap_rx.take()
    }

    pub(super) fn notify_reap(&mut self) {
        let _ = self.reap_tx.write(&[1]);
    }

    pub(super) fn completed(&mut self, child: Child, result: Result<u8, PackedError>) {
        let (status, cause) = match result {
            Ok(code) => (Status::Code(code.into()), None),
            Err(error) => (Status::Signal(libc::SIGKILL), Some(StopCause::of(error))),
        };
        if let Some(Phase::Starting(early)) = self.places.get_mut(&child) {
            // One order reader starts a single Place at a time.
            *early = Some(status);
            self.early_stop = cause;
            return;
        }
        if let Some(removed) = self.places.remove(&child) {
            if let Phase::Serving {
                control: Some(control),
                ..
            } = removed
            {
                control.revoke();
            }
            self.ended.push(child.clone());
        }
        self.tell_end(child, status, cause);
        self.notify_reap();
    }

    pub(super) fn tell_early(&mut self, child: Child, status: Status) {
        let cause = self.early_stop.take();
        self.tell_end(child, status, cause);
    }

    fn tell_end(&mut self, child: Child, status: Status, cause: Option<StopCause>) {
        self.tell(match cause {
            Some(cause) => Notice::Stopped(child, cause),
            None => Notice::Ended(child, status),
        });
    }

    pub(super) fn tell(&mut self, notice: Notice) {
        if self.stalled {
            return;
        }
        let mut writer = super::Writer::default();
        writer.u32(0);
        notice.put(&mut writer);
        let mut frame = writer.0;
        let length = (frame.len() - 4) as u32;
        frame[..4].copy_from_slice(&length.to_le_bytes());
        if let Some(queue) = &self.queue {
            if let Err(TrySendError::Full(_)) = queue.try_send(frame) {
                self.stall();
            }
            return;
        }

        // O_NONBLOCK would also affect the order reader. Keep the board
        // lock through the first send and hand off only the unwritten tail.
        let sent = loop {
            // SAFETY: the stream and frame remain live for this send.
            let n = unsafe {
                libc::send(
                    self.stream.as_raw_fd(),
                    frame.as_ptr().cast(),
                    frame.len(),
                    libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
                )
            };
            if n >= 0 {
                break n as usize;
            }
            match io::Error::last_os_error().kind() {
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock => break 0,
                _ => return,
            }
        };
        if sent == frame.len() {
            return;
        }
        let (queue, queued) = sync_channel::<Vec<u8>>(NOTICE_BACKLOG);
        let stream = self.stream.clone();
        if std::thread::Builder::new()
            .name("pack-host-notices".into())
            .spawn(move || {
                let mut writer = &*stream;
                if writer.write_all(&frame[sent..]).is_err() {
                    return;
                }
                for notice in queued {
                    if writer.write_all(&notice).is_err() {
                        return;
                    }
                }
            })
            .is_ok()
        {
            self.queue = Some(queue);
        } else {
            self.stall();
        }
    }

    fn stall(&mut self) {
        self.stalled = true;
        self.notify_reap();
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }

    pub(super) fn check(&self) -> io::Result<()> {
        if self.stalled {
            return Err(io::Error::other(NoticesStalled));
        }
        Ok(())
    }
}

pub(super) struct OrderPoll {
    pub(super) order_ready: bool,
    pub(super) reap_woken: bool,
    pub(super) timed_out: bool,
}

pub(super) fn poll_orders(
    orders: &UnixStream,
    reap_rx: &mut UnixStream,
    timeout_ms: libc::c_int,
) -> io::Result<OrderPoll> {
    let mut fds = [
        libc::pollfd {
            fd: orders.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: reap_rx.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: `fds` references open stream descriptors owned by the caller.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        let reap_woken = fds[1].revents != 0;
        if reap_woken {
            let mut drain = [0u8; 64];
            while matches!(reap_rx.read(&mut drain), Ok(n) if n > 0) {}
        }
        return Ok(OrderPoll {
            order_ready: fds[0].revents != 0,
            reap_woken,
            timed_out: ready == 0,
        });
    }
}

pub(super) fn order_pending(orders: &UnixStream) -> bool {
    let mut pfd = libc::pollfd {
        fd: orders.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: `pfd` references an open stream descriptor owned by the caller.
        let ready = unsafe { libc::poll(&mut pfd, 1, 0) };
        if ready < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return false;
        }
        return ready > 0 && pfd.revents != 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::fd::AsRawFd;

    #[test]
    fn one_order_socket_carries_fragmented_rights_and_notices_through_half_close() {
        use crate::fd_message::{read_message, write_part};
        use crate::launcher::{laws::group, session::Role};
        use std::os::fd::IntoRawFd;
        let file = std::fs::File::open("/dev/null").unwrap();
        // SAFETY: this regular file is never transferred, even in a vacant launcher slot.
        assert_eq!(
            unsafe { take_orders(file.as_raw_fd()) }
                .unwrap_err()
                .raw_os_error(),
            Some(libc::ENOTSOCK)
        );
        assert!(file.metadata().is_ok());
        let (host, mut client) = UnixStream::pair().unwrap();
        let slot = host.into_raw_fd();
        // SAFETY: the test transferred sole ownership of the socket.
        let orders = Arc::new(unsafe { take_orders(slot) }.unwrap());
        let mut board = Board::new(orders.clone()).unwrap();
        assert_eq!(board.stream.as_raw_fd(), slot);
        // SAFETY: the socket remains open throughout these flag queries.
        unsafe {
            assert_eq!(
                libc::fcntl(slot, libc::F_GETFD) & libc::FD_CLOEXEC,
                libc::FD_CLOEXEC
            );
            assert_eq!(libc::fcntl(slot, libc::F_GETFL) & libc::O_NONBLOCK, 0);
        }
        let (mut link, right) = UnixStream::pair().unwrap();
        assert_eq!(
            write_part(&mut client, &[3], &[right.as_raw_fd()]).unwrap(),
            1
        );
        drop(right);
        client.write_all(b"\0\0\0abc").unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let (bytes, mut rights) = read_message(&orders).unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(rights.len(), 1);
        UnixStream::from(rights.pop().unwrap())
            .write_all(b"x")
            .unwrap();
        let mut mark = [0];
        link.read_exact(&mut mark).unwrap();
        assert_eq!(&mark, b"x");
        assert_eq!(
            read_message(&orders).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        let child = Child {
            group: group(),
            role: Role::Serving(1),
        };
        board.tell(Notice::Started(child.clone()));
        assert_eq!(
            Notice::decode(&read_message(&client).unwrap().0).unwrap(),
            Notice::Started(child)
        );
        drop(board);
        drop(orders);
        assert_eq!(client.read(&mut mark).unwrap(), 0);
    }

    #[test]
    fn notify_reap_wakes_poll_without_blocking_even_when_repeated() {
        let (host_end, _launcher_end) = UnixStream::pair().unwrap();
        let mut board = Board::new(Arc::new(host_end)).unwrap();
        let mut rx = board.take_reap_rx().expect("reap_rx present once");
        assert!(board.take_reap_rx().is_none());

        let mut pfd = libc::pollfd {
            fd: rx.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` references an open nonblocking socket.
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 0) }, 0);

        for _ in 0..32 {
            board.notify_reap();
        }
        // SAFETY: `pfd` references an open nonblocking socket.
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 100) }, 1);
        assert_ne!(pfd.revents & libc::POLLIN, 0);

        let mut buf = [0u8; 64];
        while matches!(rx.read(&mut buf), Ok(n) if n > 0) {}
        pfd.revents = 0;
        // SAFETY: `pfd` references an open nonblocking socket.
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 0) }, 0);
    }

    #[test]
    fn backpressured_notices_preserve_frame_tails_and_order() {
        use crate::launcher::{laws::group, session::Role};
        let (socket, reader) = UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut board = Board::new(Arc::new(socket)).unwrap();
        let child = Child {
            group: group(),
            role: Role::Serving(1),
        };
        let reason = "x".repeat(2 << 20);
        board.tell(Notice::Refused(child.clone(), reason.clone()));
        board.tell(Notice::Started(child.clone()));
        board.check().unwrap();
        for expected in [
            Notice::Refused(child.clone(), reason),
            Notice::Started(child),
        ] {
            let (frame, fds) = crate::fd_message::read_message(&reader).unwrap();
            assert!(fds.is_empty());
            assert_eq!(Notice::decode(&frame).unwrap(), expected);
        }
    }

    #[test]
    fn order_pending_reflects_queued_order_bytes() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        assert!(!order_pending(&reader));
        writer.write_all(&[1]).unwrap();
        assert!(order_pending(&reader));
        let mut byte = [0u8; 1];
        reader.read_exact(&mut byte).unwrap();
        assert!(!order_pending(&reader));
    }

    #[test]
    fn early_completion_preserves_the_stop_before_started() {
        use crate::launcher::pack_host::retirement_law::notice;
        use crate::launcher::session::{Role, Status};
        use hirsel_pack::RunError;
        use hirsel_rt_kernel::run_stop::{EndReason, Stop};
        let (host, mut launcher) = UnixStream::pair().unwrap();
        let mut board = Board::new(Arc::new(host)).unwrap();
        for (generation, error, expected) in [
            (
                1,
                PackedError::Worker(RunError::Ended(EndReason::HostStop)),
                StopCause::HostStop,
            ),
            (
                2,
                PackedError::Worker(RunError::Ended(EndReason::RunStop(Stop::from_static(
                    b"synthetic",
                )))),
                StopCause::RunStop,
            ),
            (
                3,
                PackedError::Worker(RunError::Startup(1)),
                StopCause::CloseFailure,
            ),
        ] {
            let child = Child {
                group: crate::launcher::laws::group(),
                role: Role::Serving(generation),
            };
            board.places.insert(child.clone(), Phase::Starting(None));
            board.completed(child.clone(), Err(error));
            let Some(Phase::Starting(Some(status))) = board.places.remove(&child) else {
                panic!("missing early completion")
            };
            assert_eq!(status, Status::Signal(libc::SIGKILL));
            board.tell(Notice::Started(child.clone()));
            board.tell_early(child.clone(), status);
            assert_eq!(notice(&mut launcher), Notice::Started(child.clone()));
            assert_eq!(notice(&mut launcher), Notice::Stopped(child, expected));
        }
    }
}
