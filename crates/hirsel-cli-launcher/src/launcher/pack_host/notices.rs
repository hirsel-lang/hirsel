use super::{Child, Notice, Phase, Wire};
use crate::fd_message::write_message;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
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

pub(super) struct Board {
    queue: SyncSender<Vec<u8>>,
    stream: UnixStream,
    reap_tx: UnixStream,
    reap_rx: Option<UnixStream>,
    stalled: bool,
    pub(super) places: BTreeMap<Child, Phase>,
    pub(super) ended: Vec<Child>,
}

impl Board {
    pub(super) fn new(notices: UnixStream) -> io::Result<Self> {
        let (reap_rx, reap_tx) = UnixStream::pair()?;
        reap_rx.set_nonblocking(true)?;
        reap_tx.set_nonblocking(true)?;
        let (queue, queued) = sync_channel::<Vec<u8>>(NOTICE_BACKLOG);
        let mut writer = notices.try_clone()?;
        std::thread::Builder::new()
            .name("pack-host-notices".into())
            .spawn(move || {
                for notice in queued {
                    if write_message(&mut writer, &notice, &[]).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self {
            queue,
            stream: notices,
            reap_tx,
            reap_rx: Some(reap_rx),
            stalled: false,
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

    pub(super) fn tell(&mut self, notice: Notice) {
        match self.queue.try_send(notice.encode()) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => {}
            Err(TrySendError::Full(_)) => {
                self.stalled = true;
                self.notify_reap();
                let _ = self.stream.shutdown(std::net::Shutdown::Both);
            }
        }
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
    fn notify_reap_wakes_poll_without_blocking_even_when_repeated() {
        let (host_end, _launcher_end) = UnixStream::pair().unwrap();
        let mut board = Board::new(host_end).unwrap();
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
    fn order_pending_reflects_queued_order_bytes() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        assert!(!order_pending(&reader));
        writer.write_all(&[1]).unwrap();
        assert!(order_pending(&reader));
        let mut byte = [0u8; 1];
        reader.read_exact(&mut byte).unwrap();
        assert!(!order_pending(&reader));
    }
}
