#[cfg(target_os = "linux")]
use super::Backend;
use super::{Poller, Sockets};
use std::{io, os::fd::AsRawFd, sync::Arc};

impl Sockets {
    /// The ring and tag that zero-copy sends on `key` use: Some only for a
    /// socket of an io_uring poller that sends zero-copy, and only on the
    /// thread that owns its home poller, the one that may submit there (a
    /// send's completions are task work on its submitter). Registers the
    /// socket, so a send's answer readies its writer.
    pub fn send_target(&mut self, key: u64) -> io::Result<Option<(Arc<Poller>, u64)>> {
        self.register(key)?;
        let (poller, owner) = self.home(self.record(key).home);
        let poller = poller.clone();
        #[cfg(target_os = "linux")]
        if let Backend::Uring(ring) = &poller.backend
            && ring.zc
            && owner
        {
            let r = self.record_mut(key);
            let fd = r.fd.as_raw_fd();
            if !*r.zero_copy.get_or_insert_with(|| super::zero_copy_peer(fd)) {
                return Ok(None);
            }
            let index = ((key >> 2) as u32) as usize;
            let tag =
                Self::registration_tag(self.shared_unit(), index, self.slots[index].generation);
            return Ok(Some((poller, tag)));
        }
        let _ = (poller, owner);
        Ok(None)
    }

    /// A send on `key` was abandoned (cancelled or past its deadline): until
    /// the next send starts, closing the socket resets it (`SO_LINGER{1,0}`),
    /// so bytes still queued for a peer that stopped reading are dropped at
    /// once instead of being retried after the close. The caller cancels its
    /// own zero-copy send, if any: one left in the kernel holds the socket
    /// open past its close.
    pub fn abandon_send(&mut self, key: u64) {
        self.record_mut(key).abandoned = true;
        Self::linger(self.fd(key), true);
    }

    /// A send on `key` starts: a close after it delivers what it queued.
    pub fn resume_send(&mut self, key: u64) {
        let r = self.record_mut(key);
        if std::mem::take(&mut r.abandoned) {
            Self::linger(r.fd.as_raw_fd(), false);
        }
    }

    fn linger(fd: i32, reset: bool) {
        let linger = libc::linger {
            l_onoff: i32::from(reset),
            l_linger: 0,
        };
        // SAFETY: a live socket; an initialized option value.
        unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                (&raw const linger).cast(),
                size_of::<libc::linger>() as u32,
            )
        };
    }
}
