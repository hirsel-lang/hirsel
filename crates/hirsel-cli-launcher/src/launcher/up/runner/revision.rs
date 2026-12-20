use crate::launcher::up::publish_install_file;
use std::fs::{File, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

const PROFILE: &str = "profile.hcfg";
const LOCK: &str = "admission.lock";

fn open_fence(dir: &Path) -> io::Result<File> {
    let path = dir.join(LOCK);
    let open = || {
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
    };
    match open() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match publish_install_file(dir, LOCK, b"", 0o644, false) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                other => other?,
            }
            open()
        }
        other => other,
    }
}

#[test]
fn runner_profile_drain_fence_keeps_one_inode() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let installer = open_fence(dir).unwrap();
    let supervisor = open_fence(dir).unwrap();
    let inode = installer.metadata().unwrap().ino();
    supervisor.try_lock_shared().unwrap();
    assert!(matches!(
        installer.try_lock(),
        Err(TryLockError::WouldBlock)
    ));
    drop(supervisor);
    installer.try_lock().unwrap();
    publish_install_file(dir, PROFILE, b"other profile", 0o600, false).unwrap();
    let supervisor = open_fence(dir).unwrap();
    assert_eq!(supervisor.metadata().unwrap().ino(), inode);
    assert!(matches!(
        supervisor.try_lock_shared(),
        Err(TryLockError::WouldBlock)
    ));
    drop(installer);
    supervisor.try_lock_shared().unwrap();
}
