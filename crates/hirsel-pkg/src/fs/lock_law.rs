use super::{WriteError, WriteLaw, atomic_write_with, durability_barrier};
use hirsel_test_platform::fault::{self, Action, Armed, Barrier, Identity, Role};
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

static CONTROLLER: Mutex<Option<Armed>> = Mutex::new(None);

pub fn arm_lock_faults(args: &mut Vec<String>) -> io::Result<()> {
    let [flag, fd, verb, ..] = args.as_slice() else {
        return Ok(());
    };
    if flag != fault::CONTROLLER_FLAG || verb != "lock" {
        return Ok(());
    }
    let fd = fd
        .parse()
        .map_err(|_| io::Error::other("the fault controller requires an inherited socket"))?;
    // SAFETY: this entry point adopts the explicitly designated inherited
    // descriptor before opening the workspace or starting subprocesses.
    let socket = unsafe { fault::inherit(fd) }?;
    socket.set_read_timeout(Some(Duration::from_secs(30)))?;
    socket.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut slot = CONTROLLER.lock().unwrap();
    if slot.is_some() {
        return Err(io::Error::other(
            "package lock fault controller already armed",
        ));
    }
    *slot = Some(Armed::receive(socket, |role| role == Role::PackageLock)?);
    args.drain(..2);
    Ok(())
}

pub fn atomic_write_lock(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    let controller = CONTROLLER.lock().unwrap().take();
    atomic_write_with(
        path,
        |file| file.write_all(bytes),
        controller.as_ref().map(WriteLaw::PackageLock),
    )
}

fn identity(file: &File) -> io::Result<Identity> {
    let metadata = file.metadata()?;
    Ok(Identity {
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

fn observe(record: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let errno = hirsel_host_tools::errno_ptr();
    // SAFETY: the observer runs synchronously on the thread that owns the cell.
    let saved = unsafe { errno.read() };
    let result = record();
    // SAFETY: the observer has returned and the same thread still owns the cell.
    unsafe { errno.write(saved) };
    result
}

pub(super) fn sync_file(file: &File, controller: &Armed) -> io::Result<()> {
    if controller.plan().action == Action::OmitFileSync {
        return Ok(());
    }
    durability_barrier(file)?;
    observe(|| controller.report_barrier(Barrier::File(identity(file)?)))
}

pub(super) fn sync_directory(directory: &File, path: &Path, controller: &Armed) -> io::Result<()> {
    use rustix::fs::{AtFlags, statat};
    use rustix::io::Errno;

    if controller.plan().action == Action::OmitDirectorySync {
        return Ok(());
    }
    durability_barrier(directory)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("missing lock file name"))?;
    observe(|| {
        let entry = match statat(directory, name, AtFlags::SYMLINK_NOFOLLOW) {
            // Darwin's dev_t differs from Linux's.
            #[allow(clippy::unnecessary_cast)]
            Ok(stat) => Some(Identity {
                device: stat.st_dev as u64,
                inode: stat.st_ino as u64,
            }),
            Err(Errno::NOENT) => None,
            Err(error) => return Err(error.into()),
        };
        controller.report_barrier(Barrier::Directory {
            directory: identity(directory)?,
            entry,
        })
    })
}
