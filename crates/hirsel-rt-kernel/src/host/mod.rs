//! Runtime primitives that depend on the host kernel.
#[cfg(target_os = "linux")]
#[path = "clock_linux.rs"]
pub mod clock;
#[cfg(target_vendor = "apple")]
#[path = "clock_darwin.rs"]
pub mod clock;
pub mod envelope;
pub mod park;
#[cfg(target_os = "linux")]
#[path = "sys_linux.rs"]
pub mod sys;
#[cfg(target_vendor = "apple")]
#[path = "sys_darwin.rs"]
pub mod sys;

#[cfg(all(feature = "prof", target_os = "macos"))]
pub(crate) const ROLLING_CPU_IMAGE: Option<fn(&mut Vec<u8>)> = Some(sys::executable_mapping);
#[cfg(all(feature = "prof", not(target_os = "macos")))]
pub(crate) const ROLLING_CPU_IMAGE: Option<fn(&mut Vec<u8>)> = None;
#[cfg(target_os = "linux")]
#[path = "warm_linux.rs"]
pub mod warm;
#[cfg(target_vendor = "apple")]
#[path = "warm_darwin.rs"]
pub mod warm;
use crate::heap::HostMemory;
use hirsel_core_ids::launch::Metadata;

/// The launch metadata of code this host runs natively.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn native_metadata(target: &str, n_place: u64, describe: bool) -> Metadata {
    Metadata::native(target, n_place, describe)
}
#[cfg(target_os = "ios")]
pub fn native_metadata(target: &str, n_place: u64, describe: bool) -> Metadata {
    Metadata::source(target, n_place, describe)
}
#[cfg(target_os = "linux")]
#[path = "fault_linux.rs"]
pub(crate) mod fault;
#[cfg(target_vendor = "apple")]
#[path = "fault_darwin.rs"]
pub(crate) mod fault;
pub(crate) mod page_backing;

unsafe extern "C" {
    fn hs_ucontext_pcsp(context: *const libc::c_void, out: *mut usize);
}

pub(crate) unsafe fn valid_context(context: *mut libc::c_void) -> bool {
    if context.is_null() {
        return false;
    }
    #[cfg(target_vendor = "apple")]
    // SAFETY: Darwin delivers a pointer to a separate register image.
    unsafe {
        return !(*context.cast::<libc::ucontext_t>()).uc_mcontext.is_null();
    }
    #[cfg(target_os = "linux")]
    true
}

pub(crate) unsafe fn fault_pc(signal: i32, context: *mut libc::c_void) -> Option<usize> {
    let mut regs = [0; 2];
    // SAFETY: the kernel supplied this context and both outputs are writable.
    unsafe {
        if !valid_context(context) {
            return None;
        }
        hs_ucontext_pcsp(context, regs.as_mut_ptr());
    }
    let trap = cfg!(target_arch = "x86_64") && signal == libc::SIGTRAP;
    Some(regs[0].wrapping_sub(usize::from(trap)))
}

#[cfg(target_os = "linux")]
pub mod file_buffers;

#[cfg(all(test, target_os = "linux", not(miri)))]
mod stack_tests;

/// Make the whole anonymous pages of `[start, start + bytes)` inaccessible
/// (`PROT_NONE`) so they no longer count against `RLIMIT_DATA` (`VmData`).
/// Callers discard resident pages first so RSS drops too. False if the host
/// refused the protection change, leaving the range safely mapped as before.
/// # Safety
/// The caller owns the range, which holds no live data.
#[cfg(target_os = "linux")]
#[inline]
pub(crate) unsafe fn decommit(start: usize, bytes: usize) -> bool {
    #[cfg(miri)]
    {
        let _ = (start, bytes);
        true
    }
    #[cfg(not(miri))]
    // SAFETY: per the contract.
    unsafe {
        libc::mprotect(
            std::ptr::without_provenance_mut(start),
            bytes,
            libc::PROT_NONE,
        ) == 0
    }
}

/// Replace `[start, start + bytes)` with a fresh `PROT_NONE` anonymous mapping,
/// releasing both physical pages and writable commitment.
/// # Safety
/// The caller owns the range, which holds no live data.
#[cfg(target_vendor = "apple")]
#[inline]
pub(crate) unsafe fn decommit(start: usize, bytes: usize) -> bool {
    // SAFETY: per the contract; the fixed mapping replaces only the caller's range.
    unsafe {
        libc::mmap(
            std::ptr::without_provenance_mut(start),
            bytes,
            libc::PROT_NONE,
            libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_FIXED,
            -1,
            0,
        ) != libc::MAP_FAILED
    }
}

/// Discard whole anonymous private writable pages without moving the range.
/// `Ok(true)` guarantees fresh zero pages. `Ok(false)` leaves the old pages
/// mapped. `Err(HostMemory)` means the range may be unmapped and must never
/// be accessed or returned to stock.
/// # Safety
/// The caller owns the range, which holds no live data.
#[inline]
pub unsafe fn discard(start: usize, bytes: usize) -> Result<bool, HostMemory> {
    #[cfg(all(test, not(miri)))]
    if REFUSE_DISCARD.with(|refuse| refuse.get() == Some(start)) {
        // Model a refusal that destroys access to the old mapping.
        // SAFETY: the caller owns these page-aligned dead pages.
        assert_eq!(
            unsafe { libc::mprotect(start as *mut libc::c_void, bytes, libc::PROT_NONE) },
            0
        );
        return Err(HostMemory);
    }
    // SAFETY: per the contract.
    unsafe { discard_pages(start, bytes) }
}

#[cfg(all(test, not(miri)))]
thread_local! {
    pub(crate) static REFUSE_DISCARD: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

#[cfg(target_os = "linux")]
/// Return the whole anonymous private writable pages of `[start, start + bytes)`
/// to the host and keep the range mapped: its next reads are zero. False if
/// the host kept the pages as they were.
/// # Safety
/// The caller owns the range, which holds no live data.
#[inline]
unsafe fn discard_pages(start: usize, bytes: usize) -> Result<bool, HostMemory> {
    #[cfg(miri)]
    {
        let _ = (start, bytes);
        Ok(true)
    }
    #[cfg(not(miri))]
    // SAFETY: per the contract.
    unsafe {
        Ok(libc::madvise(
            std::ptr::without_provenance_mut(start),
            bytes,
            libc::MADV_DONTNEED,
        ) == 0)
    }
}

#[cfg(target_vendor = "apple")]
/// Return the whole anonymous private writable pages of `[start, start + bytes)`
/// to the host and keep the range mapped: its next reads are zero. Darwin's
/// `MADV_DONTNEED` and `MADV_FREE` keep the pages resident and charged to the
/// process, so the range gets a fresh mapping in place. A refused mapping can
/// leave the range unmapped, so it stops the run.
/// # Safety
/// The caller owns the range, which holds no live data.
#[inline]
unsafe fn discard_pages(start: usize, bytes: usize) -> Result<bool, HostMemory> {
    // SAFETY: per the contract; the fixed mapping replaces only the caller's range.
    let fresh = unsafe {
        libc::mmap(
            std::ptr::without_provenance_mut(start),
            bytes,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_FIXED,
            -1,
            0,
        )
    };
    if fresh == libc::MAP_FAILED {
        return Err(HostMemory);
    }
    Ok(true)
}

/// Count resident native pages in `[start, start + bytes)` without faulting
/// them in. Returns `0` if the range is unmapped or cannot be queried.
/// # Safety
/// `start` must be native-page-aligned and `bytes` a multiple of the native page size.
#[cfg(target_os = "linux")]
pub unsafe fn resident_pages(start: usize, bytes: usize) -> usize {
    let page = crate::extent::page_bytes();
    let count = bytes / page;
    let mut flags = vec![0u8; count];
    // SAFETY: mincore inspects residency without dereferencing the range.
    if unsafe {
        libc::mincore(
            std::ptr::without_provenance_mut(start),
            bytes,
            flags.as_mut_ptr(),
        )
    } != 0
    {
        return 0;
    }
    flags.into_iter().filter(|f| f & 1 != 0).count()
}

/// Count resident native pages in `[start, start + bytes)` without faulting
/// them in. Returns `0` if the range is unmapped or cannot be queried.
/// # Safety
/// `start` must be native-page-aligned and `bytes` a multiple of the native page size.
#[cfg(target_vendor = "apple")]
pub unsafe fn resident_pages(start: usize, bytes: usize) -> usize {
    let page = crate::extent::page_bytes();
    let count = bytes / page;
    let mut flags = vec![0 as libc::c_char; count];
    // SAFETY: mincore inspects residency without dereferencing the range.
    if unsafe {
        libc::mincore(
            std::ptr::without_provenance_mut(start),
            bytes,
            flags.as_mut_ptr(),
        )
    } != 0
    {
        return 0;
    }
    flags.into_iter().filter(|f| f & 1 != 0).count()
}

#[cfg(target_os = "linux")]
pub(crate) fn literal_file() -> std::io::Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    // SAFETY: memfd_create returns a fresh descriptor on success.
    let fd = unsafe { libc::memfd_create(c"hirsel-literals".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

#[cfg(target_vendor = "apple")]
pub(crate) fn literal_file() -> std::io::Result<std::fs::File> {
    use std::os::fd::BorrowedFd;
    // SAFETY: tmpfile creates an anonymous file. Duplicate its descriptor with
    // close-on-exec before fclose releases the stream's ownership.
    unsafe {
        let stream = libc::tmpfile();
        if stream.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let file = BorrowedFd::borrow_raw(libc::fileno(stream)).try_clone_to_owned();
        libc::fclose(stream);
        file.map(std::fs::File::from)
    }
}
