//! Private unlinked file backing and transient read-only mapping for serving
//! module admission without retaining module bytes in anonymous heap memory.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[cfg(target_os = "linux")]
fn is_memory_fs(dir: &Path) -> bool {
    let Ok(cpath) = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    // SAFETY: `statfs` writes to a zero-initialized struct for a valid NUL-terminated path.
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(cpath.as_ptr(), &mut stat) } != 0 {
        return false;
    }
    const TMPFS_MAGIC: u64 = 0x0102_1994;
    const RAMFS_MAGIC: u64 = 0x8584_58f6;
    let fs_type = stat.f_type as u64;
    fs_type == TMPFS_MAGIC || fs_type == RAMFS_MAGIC
}

#[cfg(target_os = "linux")]
fn open_tmpfile(dir: &Path) -> io::Result<File> {
    use std::os::fd::FromRawFd;

    let cpath = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes())
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    // SAFETY: `cpath` is NUL-terminated; successful descriptors are owned once.
    let fd = unsafe {
        libc::open(
            cpath.as_ptr(),
            libc::O_TMPFILE | libc::O_RDWR | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` is a fresh open descriptor returned by `open`.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn open_unlinked_in(dir: &Path) -> io::Result<File> {
    #[cfg(target_os = "linux")]
    if let Ok(file) = open_tmpfile(dir) {
        return Ok(file);
    }
    let pid = std::process::id();
    for _ in 0..16 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".hirsel-base-{pid}-{id}"));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_CLOEXEC)
            .open(&path)
        {
            Ok(file) => {
                let _ = std::fs::remove_file(&path);
                return Ok(file);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(4);
    dirs.push(PathBuf::from("/var/tmp"));
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(cache).join("hirsel"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join(".cache").join("hirsel"));
    }
    dirs.push(std::env::temp_dir());
    dirs
}

/// Create a private, unlinked read/write backing file, preferring disk-backed
/// filesystems over in-memory tmpfs/ramfs so verified edit bases never pin RAM.
pub(crate) fn create_file() -> io::Result<File> {
    let dirs = candidate_dirs();
    let mut last_err = None;
    #[cfg(target_os = "linux")]
    for dir in &dirs {
        if !dir.is_dir() && std::fs::create_dir_all(dir).is_err() {
            continue;
        }
        if is_memory_fs(dir) {
            continue;
        }
        match open_unlinked_in(dir) {
            Ok(file) => return Ok(file),
            Err(err) => last_err = Some(err),
        }
    }
    for dir in &dirs {
        if !dir.is_dir() && std::fs::create_dir_all(dir).is_err() {
            continue;
        }
        match open_unlinked_in(dir) {
            Ok(file) => return Ok(file),
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::from(io::ErrorKind::Unsupported)))
}

/// Hint to the kernel that clean pages of this backing file are not needed in RAM.
pub(crate) fn advise_cold(file: &File) {
    #[cfg(target_os = "linux")]
    // SAFETY: `file` is a valid open descriptor; `posix_fadvise` is advisory.
    unsafe {
        let _ = libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = file;
}

/// Transient read-only `mmap` of a private unlinked backing file.
/// Dropping unmaps all PTEs so steady-state process RSS from the file is zero.
pub(crate) struct MappedFile {
    ptr: *mut libc::c_void,
    len: usize,
}

impl MappedFile {
    pub(crate) fn map(file: &File, len: usize) -> io::Result<Self> {
        if len == 0 {
            return Ok(Self {
                ptr: std::ptr::NonNull::<u8>::dangling().as_ptr().cast(),
                len: 0,
            });
        }
        // SAFETY: `file` is a private unlinked file exclusively owned by the caller
        // for the lifetime of this mapping, with length `len`.
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        #[cfg(target_os = "linux")]
        // SAFETY: `ptr..ptr + len` is the mapping just created.
        unsafe {
            let _ = libc::madvise(ptr, len, libc::MADV_DONTDUMP);
        }
        Ok(Self { ptr, len })
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        if self.len == 0 {
            return &[];
        }
        // SAFETY: `self.ptr` is a valid read-only mapping of `self.len` bytes
        // backed by our exclusively owned private unlinked file.
        unsafe { std::slice::from_raw_parts(self.ptr.cast::<u8>(), self.len) }
    }
}

impl Drop for MappedFile {
    fn drop(&mut self) {
        if self.len > 0 {
            // SAFETY: `self.ptr` and `self.len` were returned by `mmap`.
            unsafe {
                libc::munmap(self.ptr, self.len);
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn has_mapped_inode(file: &File) -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let ino = file.metadata().ok()?.ino().to_string();
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        let found = maps
            .lines()
            .any(|line| line.split_whitespace().nth(4) == Some(ino.as_str()));
        Some(found)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = file;
        None
    }
}
