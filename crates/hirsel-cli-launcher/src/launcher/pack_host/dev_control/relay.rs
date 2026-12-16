use super::{AckTag, CommandTag, ControlChannel, UnixStream};
use hirsel_rt_host::runner_bindings::candidate::Owner;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

struct State {
    channel: ControlChannel,
    opening: Option<u64>,
    retiring: Option<(u64, Owner)>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    wake: UnixStream,
}

#[derive(Clone)]
pub(in super::super) struct Relay(Arc<Shared>);

impl Relay {
    pub(in super::super) fn start(
        mut channel: ControlChannel,
        current: u64,
        disconnected: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        if !channel.register_handle(current) {
            return Err(io::Error::other("invalid initial issuer handle"));
        }
        let (wake, mut reader) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                channel,
                opening: Some(current),
                retiring: None,
            }),
            changed: Condvar::new(),
            wake,
        });
        let relay = Self(shared.clone());
        std::thread::Builder::new()
            .name("pack-dev-issuer".into())
            .spawn(move || {
                loop {
                    let mut state = shared.state.lock().unwrap();
                    let result = state.pump();
                    let release = state.take_retired();
                    let closed = state.channel.is_closed() || result.is_err();
                    let mut fds = [
                        libc::pollfd {
                            fd: reader.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        },
                        libc::pollfd {
                            fd: state.channel.stream.as_raw_fd(),
                            events: libc::POLLIN
                                | if state.channel.out_len > 0 {
                                    libc::POLLOUT
                                } else {
                                    0
                                },
                            revents: 0,
                        },
                    ];
                    shared.changed.notify_all();
                    drop(state);
                    drop(release);
                    if closed {
                        break;
                    }
                    // SAFETY: both descriptors stay owned by the relay for this call.
                    let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
                    if n < 0 {
                        if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                    if fds[0].revents != 0 && !matches!(reader.read(&mut [0; 64]), Ok(1..)) {
                        break;
                    }
                }
                let mut state = shared.state.lock().unwrap();
                state.channel.fence_all();
                let _ = state.channel.stream.shutdown(std::net::Shutdown::Both);
                let retiring = state.retiring.take();
                shared.changed.notify_all();
                drop(state);
                disconnected();
                drop(retiring);
            })?;
        Ok(relay)
    }

    fn wake(&self) {
        let _ = (&self.0.wake).write(&[1]);
    }

    pub(in super::super) fn close(&self) {
        self.0.state.lock().unwrap().channel.fence_all();
        self.0.changed.notify_all();
        self.wake();
    }

    pub(in super::super) fn register(&self, handle: u64) -> bool {
        self.0.state.lock().unwrap().channel.register_handle(handle)
    }

    pub(in super::super) fn command(&self, handle: u64, tag: CommandTag, end: u64) -> Option<u64> {
        let mut state = self.0.state.lock().unwrap();
        let epoch = state.channel.enqueue(handle, tag, end).ok()?;
        drop(state);
        self.wake();
        Some(epoch)
    }

    pub(in super::super) fn defer(&self, handle: u64, owner: Owner) {
        let mut state = self.0.state.lock().unwrap();
        if !state.channel.closed && state.channel.slots.contains_key(&handle) {
            assert!(state.retiring.is_none());
            state.retiring = Some((handle, owner));
            drop(state);
            self.wake();
        }
    }

    pub(in super::super) fn live(&self, handle: u64) -> bool {
        let state = self.0.state.lock().unwrap();
        !state.channel.closed
            && state.channel.slot(handle).is_some_and(|slot| {
                !slot.revoked
                    && slot
                        .ack
                        .is_some_and(|a| a.tag == AckTag::Live && a.epoch == slot.next_epoch - 1)
            })
    }

    pub(in super::super) fn wait(
        &self,
        handle: u64,
        epoch: u64,
        tag: AckTag,
        end: Instant,
    ) -> bool {
        let mut state = self.0.state.lock().unwrap();
        loop {
            let Some(slot) = state.channel.slot(handle) else {
                return false;
            };
            if state.channel.closed
                || slot.revoked
                || slot.next_epoch - 1 != epoch
                || Instant::now() >= end
            {
                return false;
            }
            if let Some(ack) = slot.ack.filter(|ack| ack.epoch == epoch) {
                return ack.tag == tag;
            }
            state = self
                .0
                .changed
                .wait_timeout(state, end.saturating_duration_since(Instant::now()))
                .unwrap()
                .0;
        }
    }
}

impl State {
    fn pump(&mut self) -> io::Result<()> {
        self.channel.poll_inbound()?;
        if let Some(handle) = self.opening
            && let Some(ack) = self.channel.slot(handle).and_then(|slot| slot.ack)
        {
            if ack.tag != AckTag::Ready {
                return Err(io::Error::other("initial issuer refused"));
            }
            self.channel
                .enqueue(handle, CommandTag::Activate, 0)
                .map_err(io::Error::other)?;
            self.opening = None;
        }
        if self.channel.slots.values().any(|slot| {
            slot.ack.is_some_and(|ack| {
                ack.tag == AckTag::Failed
                    && slot.desired.is_some_and(|cmd| {
                        cmd.epoch == ack.epoch
                            && matches!(cmd.tag, CommandTag::Activate | CommandTag::Resume)
                    })
            })
        }) {
            return Err(io::Error::other("issuer failed to become live"));
        }
        self.channel.flush_outbound()?;
        Ok(())
    }

    fn take_retired(&mut self) -> Option<Owner> {
        let handle = self.retiring.as_ref()?.0;
        if !self.channel.slot(handle)?.retired {
            return None;
        }
        self.channel.slots.remove(&handle);
        self.retiring.take().map(|(_, owner)| owner)
    }
}
