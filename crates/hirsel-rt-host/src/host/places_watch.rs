//! Shared readiness watcher for dormant `HIRSEL_PLACES` streams.
//! Keeps idle Places off dedicated reader/writer OS threads until outbound
//! traffic or inbound socket readiness promotes them.

#[cfg(target_os = "linux")]
mod platform {
    use std::{
        collections::HashMap,
        os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        sync::{Arc, Mutex, OnceLock, PoisonError},
    };

    type Wake = Box<dyn FnOnce() + Send + 'static>;

    struct Watcher {
        epfd: Arc<OwnedFd>,
        standalone: OnceLock<bool>,
        entries: Mutex<HashMap<u64, (RawFd, Wake)>>,
    }

    impl Watcher {
        fn start() -> std::io::Result<Self> {
            // SAFETY: epoll_create1 returns a new file descriptor or -1 on error.
            let epfd = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
            if epfd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self {
                // SAFETY: epoll_create1 transferred a new descriptor.
                epfd: Arc::new(unsafe { OwnedFd::from_raw_fd(epfd) }),
                standalone: OnceLock::new(),
                entries: Mutex::new(HashMap::new()),
            })
        }

        fn spawn(&'static self) -> std::io::Result<()> {
            std::thread::Builder::new()
                .name("hirsel-places-watch".into())
                .spawn(move || self.run(-1))?;
            Ok(())
        }

        fn register(&'static self, id: u64, fd: RawFd, wake: Wake) -> bool {
            if !hirsel_rt_reactor::SlotPollers::watch_places(&self.epfd, dispatch)
                && !*self.standalone.get_or_init(|| self.spawn().is_ok())
            {
                return false;
            }
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            let mut ev = libc::epoll_event {
                events: (libc::EPOLLIN | libc::EPOLLRDHUP | libc::EPOLLONESHOT) as u32,
                u64: id,
            };
            // SAFETY: `self.epfd` is a valid epoll instance and `fd` is an open stream owned by the caller.
            if unsafe { libc::epoll_ctl(self.epfd.as_raw_fd(), libc::EPOLL_CTL_ADD, fd, &mut ev) }
                < 0
            {
                return false;
            }
            entries.insert(id, (fd, wake));
            true
        }

        fn unregister(&self, id: u64) {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((fd, _)) = entries.remove(&id) {
                // SAFETY: `fd` remains owned and open in the caller until this returns.
                unsafe {
                    libc::epoll_ctl(
                        self.epfd.as_raw_fd(),
                        libc::EPOLL_CTL_DEL,
                        fd,
                        std::ptr::null_mut(),
                    );
                }
            }
        }

        fn run(&self, timeout: i32) {
            let mut events = [libc::epoll_event { events: 0, u64: 0 }; 64];
            loop {
                // SAFETY: `self.epfd` is open for process lifetime and `events` is a valid buffer.
                let n = unsafe {
                    libc::epoll_wait(
                        self.epfd.as_raw_fd(),
                        events.as_mut_ptr(),
                        events.len() as libc::c_int,
                        timeout,
                    )
                };
                if n == 0 {
                    return;
                }
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                let mut ready = Vec::new();
                {
                    let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
                    for ev in &events[..n as usize] {
                        let id = ev.u64;
                        if let Some((fd, wake)) = entries.remove(&id) {
                            // SAFETY: `fd` stays owned by the caller while listed in `entries`.
                            unsafe {
                                libc::epoll_ctl(
                                    self.epfd.as_raw_fd(),
                                    libc::EPOLL_CTL_DEL,
                                    fd,
                                    std::ptr::null_mut(),
                                );
                            }
                            ready.push(wake);
                        }
                    }
                }
                for wake in ready {
                    wake();
                }
            }
        }
    }

    static WATCHER: OnceLock<Option<Watcher>> = OnceLock::new();

    fn dispatch() {
        if let Some(Some(watcher)) = WATCHER.get() {
            watcher.run(0);
        }
    }

    pub(crate) fn register(id: u64, fd: RawFd, wake: impl FnOnce() + Send + 'static) -> bool {
        WATCHER
            .get_or_init(|| Watcher::start().ok())
            .as_ref()
            .is_some_and(|w| w.register(id, fd, Box::new(wake)))
    }

    pub(crate) fn unregister(id: u64) {
        if let Some(Some(w)) = WATCHER.get() {
            w.unregister(id);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use std::os::fd::RawFd;

    pub(crate) fn register(_id: u64, _fd: RawFd, _wake: impl FnOnce() + Send + 'static) -> bool {
        false
    }

    pub(crate) fn unregister(_id: u64) {}
}

pub(crate) use platform::{register, unregister};
