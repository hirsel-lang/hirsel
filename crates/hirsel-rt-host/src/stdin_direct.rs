//! Direct non-blocking stdin reads and descriptor classification.
use crate::stdin::other;
use hirsel_rt_kernel::provider::{Buffer, Outcome};
use hirsel_rt_kernel::units::{HostCall, off_slot};
use std::os::fd::RawFd;

/// Page-aligned cap below `i32::MAX` accepted by both Linux and Darwin syscalls.
const MAX_DIRECT_READ: usize = 0x7fff_f000;

#[cfg(feature = "unit-check")]
pub mod stats {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct Snapshot {
        pub staging_allocs: u64,
        pub staging_alloc_bytes: u64,
        pub staging_copied_bytes: u64,
        pub direct_reads: u64,
        pub direct_read_bytes: u64,
        pub helper_reads: u64,
    }

    #[derive(Default)]
    pub(crate) struct Counters([AtomicU64; 6]);

    pub(crate) const STAGING_ALLOCS: usize = 0;
    pub(crate) const STAGING_ALLOC_BYTES: usize = 1;
    pub(crate) const STAGING_COPIED_BYTES: usize = 2;
    pub(crate) const DIRECT_READS: usize = 3;
    pub(crate) const DIRECT_READ_BYTES: usize = 4;
    pub(crate) const HELPER_READS: usize = 5;

    impl Counters {
        pub(crate) fn add(&self, slot: usize, delta: u64) {
            if let Some(counter) = self.0.get(slot) {
                counter.fetch_add(delta, Relaxed);
            }
        }

        pub(crate) fn snapshot(&self) -> Snapshot {
            Snapshot {
                staging_allocs: self.0[STAGING_ALLOCS].load(Relaxed),
                staging_alloc_bytes: self.0[STAGING_ALLOC_BYTES].load(Relaxed),
                staging_copied_bytes: self.0[STAGING_COPIED_BYTES].load(Relaxed),
                direct_reads: self.0[DIRECT_READS].load(Relaxed),
                direct_read_bytes: self.0[DIRECT_READ_BYTES].load(Relaxed),
                helper_reads: self.0[HELPER_READS].load(Relaxed),
            }
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ReadMode {
    RegularFile = 0,
    Socket = 1,
    NonblockReadv = 2,
    Buffered = 3,
}

impl ReadMode {
    pub(super) fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::RegularFile,
            1 => Self::Socket,
            2 => Self::NonblockReadv,
            _ => Self::Buffered,
        }
    }
}

pub(super) fn classify(fd: RawFd) -> ReadMode {
    // SAFETY: a zeroed stat is a valid output slot for fstat.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: fd is owned by Stream and stat is writable.
    if unsafe { libc::fstat(fd, &mut stat) } != 0 {
        return ReadMode::Buffered;
    }
    match stat.st_mode & libc::S_IFMT {
        libc::S_IFREG => ReadMode::RegularFile,
        libc::S_IFSOCK => ReadMode::Socket,
        libc::S_IFIFO if crate::host::file::SUPPORTS_PIPE_NOWAIT => ReadMode::NonblockReadv,
        libc::S_IFCHR if crate::host::file::SUPPORTS_PIPE_NOWAIT => {
            // SAFETY: fd is owned by Stream.
            if unsafe { libc::isatty(fd) } == 1 {
                ReadMode::Buffered
            } else {
                ReadMode::NonblockReadv
            }
        }
        _ => ReadMode::Buffered,
    }
}

pub(super) enum DirectRead {
    Done(Outcome),
    WouldBlock,
    Unsupported,
}

fn finish_direct(
    buffer: &mut Buffer,
    n: usize,
    #[cfg(feature = "unit-check")] stats: &stats::Counters,
) -> Outcome {
    buffer.len += n;
    #[cfg(feature = "unit-check")]
    {
        stats.add(stats::DIRECT_READS, 1);
        stats.add(stats::DIRECT_READ_BYTES, n as u64);
    }
    Outcome {
        value: n as u64,
        ..Outcome::default()
    }
}

/// # Safety
/// `fd` is open and `buffer` pins its writable spare extent through this call.
pub(super) unsafe fn read_regular_file(
    fd: RawFd,
    buffer: &mut Buffer,
    #[cfg(feature = "unit-check")] stats: &stats::Counters,
) -> Outcome {
    let len = (buffer.capacity - buffer.len).min(MAX_DIRECT_READ);
    // SAFETY: caller pins the writable spare extent for this synchronous call.
    let dst = unsafe { buffer.data.add(buffer.len) };
    if crate::host::file::SUPPORTS_PIPE_NOWAIT && hirsel_rt_kernel::unit::untied() {
        // SAFETY: fd and dst..dst+len remain pinned through the non-blocking read.
        match unsafe { crate::host::file::read_nowait(fd, dst, len) } {
            Ok(n) => {
                return finish_direct(
                    buffer,
                    n as usize,
                    #[cfg(feature = "unit-check")]
                    stats,
                );
            }
            Err(libc::EAGAIN | libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL) => {}
            Err(code) => return other(code as u32),
        }
    }
    struct Dst(*mut u8);
    // SAFETY: the unit stays parked with `buffer` pinned until this bounded read returns.
    unsafe impl Send for Dst {}
    let dst = Dst(dst);
    let read = off_slot(HostCall::Bounded, move || {
        let dst = dst;
        crate::os_net::retry(|| unsafe { libc::read(fd, dst.0.cast(), len) })
    });
    match read {
        Ok(n) => finish_direct(
            buffer,
            n as usize,
            #[cfg(feature = "unit-check")]
            stats,
        ),
        Err(code) => other(code as u32),
    }
}

/// # Safety
/// `fd` is open and `buffer` pins its writable spare extent through this non-blocking call.
pub(super) unsafe fn try_direct_nonblock(
    fd: RawFd,
    mode: ReadMode,
    buffer: &mut Buffer,
    #[cfg(feature = "unit-check")] stats: &stats::Counters,
) -> DirectRead {
    let len = (buffer.capacity - buffer.len).min(MAX_DIRECT_READ);
    // SAFETY: caller pins the writable spare extent for this non-blocking call.
    let dst = unsafe { buffer.data.add(buffer.len) };
    let read = match mode {
        ReadMode::Socket => {
            crate::os_net::retry(|| unsafe { libc::recv(fd, dst.cast(), len, libc::MSG_DONTWAIT) })
        }
        ReadMode::NonblockReadv => {
            // SAFETY: fd and dst..dst+len remain pinned through the non-blocking read.
            unsafe { crate::host::file::read_nowait(fd, dst, len) }
        }
        ReadMode::RegularFile | ReadMode::Buffered => return DirectRead::Unsupported,
    };
    match read {
        Ok(n) => DirectRead::Done(finish_direct(
            buffer,
            n as usize,
            #[cfg(feature = "unit-check")]
            stats,
        )),
        Err(libc::EAGAIN) => DirectRead::WouldBlock,
        #[allow(unreachable_patterns)]
        Err(libc::EWOULDBLOCK) => DirectRead::WouldBlock,
        Err(libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL | libc::ESPIPE | libc::ENOTSOCK) => {
            DirectRead::Unsupported
        }
        Err(code) => DirectRead::Done(other(code as u32)),
    }
}
