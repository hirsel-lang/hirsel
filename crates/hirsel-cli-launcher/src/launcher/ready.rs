use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io;
use std::os::fd::{OwnedFd, RawFd};
use std::rc::Rc;
use std::time::Duration;

use crate::host::spawn::ExitSource;

/// A poll(2) interest mask.
pub(super) type Ready = libc::c_short;

pub(super) const READ: Ready = libc::POLLIN;
pub(super) const CHANGE: Ready = libc::POLLPRI;
pub(super) const NONE: Ready = 0;

/// One readiness report, naming the registration that fired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadyEvent {
    token: u64,
}

impl ReadyEvent {
    pub(crate) const EMPTY: Self = Self { token: 0 };

    pub(crate) fn token(&self) -> u64 {
        self.token
    }
}

type Registry = Rc<RefCell<BTreeMap<u64, (RawFd, Ready)>>>;

pub(super) struct Readiness {
    registry: Registry,
    exited_before_watch: Cell<bool>,
    last_token: Cell<u64>,
}

impl Readiness {
    pub(super) fn new() -> io::Result<Self> {
        Ok(Self {
            registry: Rc::default(),
            exited_before_watch: Cell::new(false),
            last_token: Cell::new(0),
        })
    }

    fn registration(&self, fd: Option<RawFd>) -> io::Result<Watch> {
        let token = self
            .last_token
            .get()
            .checked_add(1)
            .ok_or_else(|| io::Error::other("launcher watch tokens exhausted"))?;
        self.last_token.set(token);
        Ok(Watch {
            registry: Rc::clone(&self.registry),
            fd,
            token,
            interest: NONE,
            exited: false,
            _source: None,
        })
    }

    pub(super) fn watch(&self, fd: RawFd, interest: Ready) -> io::Result<Watch> {
        let mut watch = self.registration(Some(fd))?;
        watch.set(interest)?;
        Ok(watch)
    }

    pub(super) fn watch_exit(&self, child: &super::spawn::Spawned) -> io::Result<Watch> {
        self.watch_exit_source(child.exit_source())
    }

    pub(super) fn watch_exit_source(&self, source: ExitSource) -> io::Result<Watch> {
        match source.descriptor() {
            Ok((fd, owned)) => {
                let mut watch = self.registration(Some(fd))?;
                watch._source = owned;
                watch.set(READ)?;
                Ok(watch)
            }
            Err(error) if error.raw_os_error() == Some(libc::ESRCH) => {
                let mut watch = self.registration(None)?;
                watch.exited = true;
                self.exited_before_watch.set(true);
                Ok(watch)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn wait(
        &self,
        timeout: Option<Duration>,
        events: &mut [ReadyEvent],
    ) -> io::Result<usize> {
        let timeout = if self.exited_before_watch.take() {
            Some(Duration::ZERO)
        } else {
            timeout
        };
        let (tokens, mut records): (Vec<u64>, Vec<libc::pollfd>) = self
            .registry
            .borrow()
            .iter()
            .map(|(&token, &(fd, interest))| {
                (
                    token,
                    libc::pollfd {
                        fd,
                        events: interest,
                        revents: 0,
                    },
                )
            })
            .unzip();
        let millis = timeout.map_or(-1, |timeout| {
            libc::c_int::try_from(timeout.as_nanos().div_ceil(1_000_000))
                .unwrap_or(libc::c_int::MAX)
        });
        // SAFETY: poll reads and writes only the records it is given.
        let rc = unsafe { libc::poll(records.as_mut_ptr(), records.len() as libc::nfds_t, millis) };
        if rc < 0 {
            let error = io::Error::last_os_error();
            return match error.kind() {
                io::ErrorKind::Interrupted => Ok(0),
                _ => Err(error),
            };
        }
        let mut count = 0;
        for (token, record) in tokens.into_iter().zip(&records) {
            if count == events.len() {
                break;
            }
            let fired = record.events | libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
            if record.revents & fired != 0 {
                events[count] = ReadyEvent { token };
                count += 1;
            }
        }
        Ok(count)
    }
}

/// Keep the registration with its descriptor. Drop the watch before the file,
/// since a serving process can still hold a duplicate of the listener.
pub(super) struct Watch {
    registry: Registry,
    fd: Option<RawFd>,
    token: u64,
    interest: Ready,
    exited: bool,
    _source: Option<OwnedFd>,
}

impl Watch {
    pub(super) fn set(&mut self, interest: Ready) -> io::Result<()> {
        if let Some(fd) = self.fd {
            let mut registry = self.registry.borrow_mut();
            if interest == NONE {
                registry.remove(&self.token);
            } else {
                registry.insert(self.token, (fd, interest));
            }
        }
        self.interest = interest;
        Ok(())
    }

    pub(super) fn token(&self) -> u64 {
        self.token
    }

    pub(super) fn is_exited(&self) -> bool {
        self.exited
    }

    pub(super) fn fired(&self, events: &[ReadyEvent]) -> bool {
        self.exited || self.interest != NONE && events.iter().any(|event| event.token == self.token)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.registry.borrow_mut().remove(&self.token);
    }
}
