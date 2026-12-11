//! Law-only points for a directly launched native Store fixture.

use hirsel_rt_kernel::units::{HostCall, off_slot};
pub(super) use hirsel_test_platform::fault::disk::Operation;
use hirsel_test_platform::fault::{
    self, Identity,
    disk::{Disk, Event, FileRole, Site},
};
use std::ffi::CStr;
use std::io::{self, Read};
use std::os::fd::RawFd;
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::PathBuf;
use std::sync::OnceLock;

struct Store {
    root: PathBuf,
    identity: Identity,
    controller: Disk,
}

static STORE: OnceLock<Store> = OnceLock::new();

pub(crate) fn start(fd: RawFd) -> io::Result<()> {
    // SAFETY: startup designates an inherited descriptor before any guest executes.
    let socket = unsafe { fault::inherit(fd)? };
    let root = std::env::current_dir()?;
    let metadata = root.metadata()?;
    let identity = Identity {
        device: metadata.dev(),
        inode: metadata.ino(),
    };
    let mut image = std::fs::File::open(std::env::current_exe()?)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0; 65536];
    loop {
        let count = image.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    let image = hash
        .finish()
        .as_ref()
        .try_into()
        .map_err(io::Error::other)?;
    let controller = Disk::receive(socket, identity, image)?;
    STORE
        .set(Store {
            root,
            identity,
            controller,
        })
        .map_err(|_| io::Error::other("disk fault controller already installed"))
}

fn stat(fd: RawFd) -> Option<libc::stat> {
    let mut value = std::mem::MaybeUninit::uninit();
    // SAFETY: fstat initializes value on success. The caller retains the fd.
    (unsafe { libc::fstat(fd, value.as_mut_ptr()) } == 0).then(|| unsafe { value.assume_init() })
}

#[allow(
    clippy::unnecessary_cast,
    reason = "dev_t and ino_t have different widths on Linux and Darwin"
)]
fn identity(stat: &libc::stat) -> Identity {
    Identity {
        device: stat.st_dev as u64,
        inode: stat.st_ino as u64,
    }
}

#[cfg(target_os = "linux")]
fn path(fd: RawFd) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/self/fd/{fd}")).ok()
}

#[cfg(target_os = "macos")]
fn path(fd: RawFd) -> Option<PathBuf> {
    let mut bytes = [0; libc::PATH_MAX as usize];
    // SAFETY: the live fd is held by the provider and F_GETPATH writes at most PATH_MAX bytes.
    if unsafe {
        libc::fcntl(
            fd,
            libc::F_GETPATH,
            bytes.as_mut_ptr().cast::<libc::c_char>(),
        )
    } < 0
    {
        return None;
    }
    let name = CStr::from_bytes_until_nul(&bytes).ok()?;
    Some(std::ffi::OsStr::from_bytes(name.to_bytes()).into())
}

// The caller snapshots and restores errno across metadata, slot handoff and
// reporting. A ring completion already holds errno in its result.
#[cfg(target_os = "linux")]
fn errno_slot() -> *mut i32 {
    // SAFETY: libc returns the current thread's errno location.
    unsafe { libc::__errno_location() }
}

#[cfg(target_os = "macos")]
fn errno_slot() -> *mut i32 {
    // SAFETY: libc returns the current thread's errno location.
    unsafe { libc::__error() }
}

fn preserve_errno<T>(call: impl FnOnce(i32) -> T) -> T {
    // SAFETY: this reads the current thread's errno. A parked unit can resume on
    // a different thread, so obtain the location again before restoring it.
    let saved = unsafe { *errno_slot() };
    let answer = call(saved);
    unsafe { *errno_slot() = saved };
    answer
}

pub(super) fn file(
    fd: RawFd,
    operation: Operation,
    offset: Option<i64>,
    offered: usize,
    ring: bool,
) -> Option<Event<'static>> {
    let store = STORE.get()?;
    preserve_errno(|_| {
        let stat = stat(fd)?;
        let object = identity(&stat);
        let kind = stat.st_mode & libc::S_IFMT;
        let file_path;
        let (role, name) = if kind == libc::S_IFDIR && object == store.identity {
            (FileRole::Root, b".".as_slice())
        } else if kind == libc::S_IFREG && object.device == store.identity.device {
            file_path = path(fd)?;
            if file_path.parent()? != store.root {
                return None;
            }
            let name = file_path.file_name()?.as_bytes();
            (FileRole::from_name(name)?, name)
        } else {
            return None;
        };
        let offset = match offset {
            Some(offset) => offset,
            None if matches!(operation, Operation::Write) => {
                // SAFETY: the regular file is live. SEEK_CUR leaves the cursor in place.
                unsafe { libc::lseek(fd, 0, libc::SEEK_CUR) }
            }
            None => -1,
        };
        Some(begin(
            store,
            Site {
                operation,
                role,
                identity: object,
                name: name.into(),
                offset,
                offered: offered as u64,
                ring,
            },
        ))
    })
}

pub(super) fn rename(
    from: RawFd,
    source: &CStr,
    to: RawFd,
    dest: &CStr,
    ring: bool,
) -> Option<Event<'static>> {
    let store = STORE.get()?;
    let name = dest.to_bytes();
    if source.to_bytes() != b"MANIFEST.tmp" || FileRole::from_name(name) != Some(FileRole::Slot) {
        return None;
    }
    preserve_errno(|_| {
        if identity(&stat(from)?) != store.identity || identity(&stat(to)?) != store.identity {
            return None;
        }
        let mut stat = std::mem::MaybeUninit::uninit();
        // SAFETY: the parent and source leaf are live, and the final link is not followed.
        if unsafe {
            libc::fstatat(
                from,
                source.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } != 0
        {
            return None;
        }
        // SAFETY: fstatat succeeded.
        let object = identity(&unsafe { stat.assume_init() });
        Some(begin(
            store,
            Site {
                operation: Operation::Rename,
                role: FileRole::Slot,
                identity: object,
                name: name.into(),
                offset: -1,
                offered: 0,
                ring,
            },
        ))
    })
}

fn begin(store: &'static Store, site: Site) -> Event<'static> {
    // A worker must remain able to drive its ring while the controller fills
    // the volume. No file-table or ring borrow crosses this handoff.
    off_slot(HostCall::PeerWait, || store.controller.begin(site)).unwrap_or_else(disconnected)
}

pub(super) fn raw(event: Option<Event<'static>>, result: i64) {
    if let Some(event) = event {
        preserve_errno(|saved| finish(event, result, if result < 0 { saved } else { 0 }));
    }
}

#[cfg(target_os = "linux")]
pub(super) fn cqe(event: Option<Event<'static>>, result: &io::Result<i32>) {
    if let Some(event) = event {
        preserve_errno(|_| match result {
            Ok(value) => finish(event, i64::from(*value), 0),
            Err(error) => finish(event, -1, error.raw_os_error().unwrap_or(libc::EIO)),
        });
    }
}

fn finish(event: Event<'static>, result: i64, errno: i32) {
    off_slot(HostCall::PeerWait, || event.finish(result, errno)).unwrap_or_else(disconnected);
}

fn disconnected<T>(error: io::Error) -> T {
    eprintln!("disk fault controller: {error}");
    std::process::exit(122);
}
