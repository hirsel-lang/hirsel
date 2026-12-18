//! Sealed runs of relocated text (PACK-4 on Linux serving images). An object is
//! filled once through a temporary RW/NX view, sealed against every write and size
//! change, and then only ever mapped read-execute, at any address whose data sits
//! at the displacement its text was relocated for.

use super::{band_fd, done, exec_memfd};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};

const SEALS: libc::c_int =
    libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;

/// One sealed read-only executable object.
pub(crate) struct Sealed {
    fd: OwnedFd,
    len: usize,
    identity: Identity,
}

/// A backing file as `/proc/self/maps` names it: device major, minor and inode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Identity(pub(crate) u32, pub(crate) u32, pub(crate) u64);

/// One mapping of a sealed object inside the text band.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Overlay {
    pub(crate) at: usize,
    pub(crate) len: usize,
    pub(crate) offset: usize,
    pub(crate) identity: Identity,
}

/// Map `[at, at + len)` of `fd` at `offset` as `MAP_SHARED` and read-execute,
/// replacing only the loader's own mapping there. The new mapping is excluded
/// from fork children and core dumps before it becomes executable.
fn map_rx(fd: libc::c_int, at: usize, len: usize, offset: usize) -> io::Result<()> {
    // SAFETY: `[at, at + len)` lies inside the loader's own text band reservation.
    unsafe {
        let mapped = libc::mmap(
            at as *mut libc::c_void,
            len,
            libc::PROT_NONE,
            libc::MAP_SHARED | libc::MAP_FIXED,
            fd,
            offset as libc::off_t,
        );
        if mapped == libc::MAP_FAILED {
            let error = io::Error::last_os_error();
            keep_reserved(at, len);
            return Err(error);
        }
        for advice in [libc::MADV_DONTFORK, libc::MADV_DONTDUMP] {
            done(libc::madvise(mapped, len, advice).into())?;
        }
        done(libc::mprotect(mapped, len, libc::PROT_READ | libc::PROT_EXEC).into())
    }
}

/// A failed fixed mapping can leave holes. Reserve them again without replacing
/// anything, so no other mapping can land inside the band.
fn keep_reserved(at: usize, len: usize) {
    let page = super::page();
    for page_at in (at..at + len).step_by(page) {
        // SAFETY: NOREPLACE maps only where nothing is mapped, inside our band.
        let held = unsafe {
            libc::mmap(
                page_at as *mut libc::c_void,
                page,
                libc::PROT_NONE,
                libc::MAP_PRIVATE
                    | libc::MAP_ANONYMOUS
                    | libc::MAP_NORESERVE
                    | libc::MAP_FIXED_NOREPLACE,
                -1,
                0,
            )
        };
        if held != libc::MAP_FAILED && held as usize != page_at {
            // An old kernel ignored the hint: give back the stray mapping.
            // SAFETY: `held` is the page this call just mapped.
            unsafe { libc::munmap(held, page) };
        }
    }
}

impl Sealed {
    /// A sealed object of `len` bytes, a page multiple, whose contents `fill`
    /// writes. No writable mapping of it survives, so no process can change it.
    pub(crate) fn build<E>(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
    ) -> io::Result<Result<Self, E>> {
        assert!(len > 0 && len.is_multiple_of(super::page()));
        let fd = exec_memfd(c"hirsel-text-run")?;
        let raw = fd.as_raw_fd();
        // SAFETY: the fd is owned and the length fits off_t.
        done(unsafe { libc::ftruncate(raw, len as libc::off_t) }.into())?;
        // SAFETY: a fresh shared mapping of our own memfd at a kernel-chosen address.
        let writer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_NONE,
                libc::MAP_SHARED,
                raw,
                0,
            )
        };
        if writer == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let unmap = || {
            // SAFETY: `writer` is this function's own mapping of `len` bytes.
            unsafe { libc::munmap(writer, len) };
        };
        // SAFETY: as above. The view is never executable.
        let opened = unsafe {
            [libc::MADV_DONTFORK, libc::MADV_DONTDUMP]
                .into_iter()
                .try_for_each(|advice| done(libc::madvise(writer, len, advice).into()))
                .and_then(|()| {
                    done(libc::mprotect(writer, len, libc::PROT_READ | libc::PROT_WRITE).into())
                })
        };
        if let Err(error) = opened {
            unmap();
            return Err(error);
        }
        // SAFETY: the writer view is ours alone for `len` bytes until unmapped below.
        let bytes = unsafe { std::slice::from_raw_parts_mut(writer.cast::<u8>(), len) };
        let filled = fill(bytes);
        if filled.is_ok() {
            super::clean(writer as usize, len);
        }
        unmap();
        if let Err(error) = filled {
            return Ok(Err(error));
        }
        // SAFETY: fcntl and fstat on our own fd.
        unsafe {
            done(libc::fcntl(raw, libc::F_ADD_SEALS, SEALS).into())?;
            if libc::fcntl(raw, libc::F_GET_SEALS) & SEALS != SEALS {
                return Err(io::ErrorKind::Unsupported.into());
            }
            let mut stat: libc::stat = std::mem::zeroed();
            done(libc::fstat(raw, &mut stat).into())?;
            let identity = Identity(
                libc::major(stat.st_dev),
                libc::minor(stat.st_dev),
                stat.st_ino,
            );
            Ok(Ok(Self { fd, len, identity }))
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Map `[offset, offset + len)` of the object read-execute at `at`.
    pub(crate) fn map(&self, at: usize, offset: usize, len: usize) -> io::Result<Overlay> {
        assert!(offset + len <= self.len);
        map_rx(self.fd.as_raw_fd(), at, len, offset)?;
        Ok(Overlay {
            at,
            len,
            offset,
            identity: self.identity,
        })
    }
}

/// Map the band's own backing file back over `[at, at + len)` of the text band
/// at `rx`, read-execute, replacing any sealed run there.
pub(crate) fn restore(rx: usize, at: usize, len: usize) -> io::Result<()> {
    let fd = band_fd(rx).ok_or(io::ErrorKind::NotFound)?;
    map_rx(fd, at, len, at - rx)
}
