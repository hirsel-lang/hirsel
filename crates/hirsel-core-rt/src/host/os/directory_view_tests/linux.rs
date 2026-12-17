use super::*;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};

pub(super) fn refuses_without_opening(view: &DirView, path: &std::path::Path) {
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: inotify_init1 returns a fresh descriptor on success.
    let mut events = unsafe {
        let fd = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        assert!(fd >= 0);
        File::from_raw_fd(fd)
    };
    // SAFETY: the monitor and name stay live for the call.
    assert!(
        unsafe { libc::inotify_add_watch(events.as_raw_fd(), name.as_ptr(), libc::IN_OPEN) } >= 0
    );
    denied(view.open_regular(path.file_name().unwrap().as_bytes()));
    assert_eq!(
        events.read(&mut [0; 128]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(
        File::options()
            .read(true)
            .custom_flags(libc::O_NOCTTY)
            .open(path)
            .unwrap(),
    );
    assert!(events.read(&mut [0; 128]).unwrap() > 0);
}

#[test]
fn regular_capture_never_opens_a_terminal_for_data() {
    crate::openat2_required::require();
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: openpty initializes both descriptors. No name buffer or settings are supplied.
    let (_master, slave) = unsafe {
        assert_eq!(
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            ),
            0
        );
        (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    };
    let path = fs::read_link(format!("/proc/self/fd/{}", slave.as_raw_fd())).unwrap();
    assert!(
        fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_char_device()
    );
    refuses_without_opening(&root(path.parent().unwrap(), 2), &path);
}

#[test]
fn procfs_probe_pins_success_and_remembers_refusal() {
    use hirsel_rt_host::host::linux::path::probe_directories;
    let ordinary = tempfile::tempdir().unwrap();
    let other = std::ffi::CString::new(ordinary.path().as_os_str().as_bytes()).unwrap();
    let missing =
        std::ffi::CString::new(ordinary.path().join("missing").as_os_str().as_bytes()).unwrap();
    let proc = c"/proc/self/fd";
    for denied_path in [other.as_c_str(), missing.as_c_str()] {
        let [first, second] = probe_directories([denied_path, proc]);
        denied(first);
        denied(second);
    }
    let [first, second] = probe_directories([proc, &other]);
    first.unwrap();
    second.unwrap();
}
