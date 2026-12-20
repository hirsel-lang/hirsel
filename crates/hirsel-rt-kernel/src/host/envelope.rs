//! Host limits used for scheduler startup admission.
use std::io;

pub(crate) const HAS_IO_URING: bool = cfg!(target_os = "linux");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostEnvelope {
    pub page_bytes: usize,
    pub allowed_cpus: usize,
    pub memory_limit: Option<u64>,
    pub address_space_limit: Option<u64>,
    pub thread_limit: Option<usize>,
    pub memlock_limit: Option<u64>,
}

impl HostEnvelope {
    #[inline]
    pub fn observe() -> io::Result<Self> {
        // SAFETY: sysconf needs no storage or initialized process state.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_bytes = usize::try_from(page)
            .ok()
            .filter(|p| p.is_power_of_two() && (4096..=65536).contains(p))
            .ok_or_else(|| io::Error::other(format!("unsupported host page size {page}")))?;
        let rlimit = |resource| {
            let mut limit = std::mem::MaybeUninit::<libc::rlimit>::uninit();
            // SAFETY: getrlimit fills the structure on success.
            let limit = unsafe {
                if libc::getrlimit(resource, limit.as_mut_ptr()) != 0 {
                    return Err(io::Error::last_os_error());
                }
                limit.assume_init().rlim_cur
            };
            Ok((limit != libc::RLIM_INFINITY).then_some(limit))
        };
        let address_space_limit = rlimit(libc::RLIMIT_AS)?;
        let mut memory_limit = min_limit(rlimit(libc::RLIMIT_DATA)?, address_space_limit);
        let mut thread_limit = rlimit(libc::RLIMIT_NPROC)?.and_then(|n| usize::try_from(n).ok());
        let memlock_limit = if cfg!(target_os = "linux") {
            rlimit(libc::RLIMIT_MEMLOCK)?
        } else {
            None
        };
        if let Some(limits) = cgroup_limits() {
            memory_limit = min_limit(memory_limit, limits.0);
            thread_limit = min_limit(thread_limit, limits.1);
        }
        Ok(Self {
            page_bytes,
            allowed_cpus: std::thread::available_parallelism().map_or(1, usize::from),
            memory_limit,
            address_space_limit,
            thread_limit,
            memlock_limit,
        })
    }

    #[cfg(feature = "unit-check")]
    pub const UNLIMITED: Self = Self {
        page_bytes: 4096,
        allowed_cpus: 1,
        memory_limit: None,
        address_space_limit: None,
        thread_limit: None,
        memlock_limit: None,
    };
}

#[inline]
pub(crate) fn min_limit<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(target_os = "linux")]
const PROC_MOUNTINFO_CAPACITY: usize = 8192;
#[cfg(target_os = "linux")]
const PROC_CGROUP_CAPACITY: usize = 512;

/// Read a procfs file whose `statx` size is 0 using an 8 KiB stack buffer so
/// typical `/proc/self/mountinfo` and `/proc/self/cgroup` files complete in 1–2
/// `read` syscalls without `statx` or doubling `Vec` reallocations.
#[cfg(target_os = "linux")]
fn read_proc_file(path: &std::path::Path, initial_capacity: usize) -> io::Result<String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path)?;
    let mut out = Vec::with_capacity(initial_capacity);
    let mut chunk = [0u8; 8192];
    loop {
        match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    String::from_utf8(out).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(target_os = "linux")]
fn read_cgroup_u64(path: &std::path::Path) -> Option<u64> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 64];
    let mut len = 0;
    loop {
        match file.read(&mut buf[len..]) {
            Ok(0) => break,
            Ok(n) => {
                len += n;
                if len == buf.len() {
                    return None;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    std::str::from_utf8(&buf[..len]).ok()?.trim().parse().ok()
}

#[cfg(target_os = "linux")]
fn cgroup_limits() -> Option<(Option<u64>, Option<usize>)> {
    let mountinfo = read_proc_file(
        std::path::Path::new("/proc/self/mountinfo"),
        PROC_MOUNTINFO_CAPACITY,
    )
    .ok()?;
    let membership = read_proc_file(
        std::path::Path::new("/proc/self/cgroup"),
        PROC_CGROUP_CAPACITY,
    )
    .ok()?;
    cgroup_limits_from(&mountinfo, &membership)
}

#[cfg(target_os = "linux")]
fn cgroup_limits_from(mountinfo: &str, membership: &str) -> Option<(Option<u64>, Option<usize>)> {
    let resolved = hirsel_core_ids::cgroup::resolve_mounted(mountinfo, membership).ok()?;
    let mut memory = None;
    let mut threads = None;
    // An ancestor can be tighter than the leaf. "max" has no numeric value.
    // Stop at the cgroup v2 mount root so we never probe `/sys/fs`, `/sys`, or `/`.
    for path in resolved.ancestors() {
        if let Some(maximum) = read_cgroup_u64(&path.join("memory.max")) {
            memory = min_limit(memory, Some(maximum));
        }
        if let Some(maximum) =
            read_cgroup_u64(&path.join("pids.max")).and_then(|v| usize::try_from(v).ok())
            && let Some(current) =
                read_cgroup_u64(&path.join("pids.current")).and_then(|v| usize::try_from(v).ok())
        {
            threads = min_limit(threads, Some(maximum.saturating_sub(current)));
        }
    }
    Some((memory, threads))
}

#[cfg(not(target_os = "linux"))]
fn cgroup_limits() -> Option<(Option<u64>, Option<usize>)> {
    None
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used, reason = "unit test fixture assertions")]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "hirsel-envelope-{tag}-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cgroup_walk_stops_at_mount_root_and_preserves_ancestor_limits() {
        let root = TempDir::new("walk");
        let sys_fs = root.0.join("sys/fs");
        let mount_root = sys_fs.join("cgroup");
        let slice = mount_root.join("user.slice");
        let scope = slice.join("app.scope");
        std::fs::create_dir_all(&scope).unwrap();

        // Tighter decoy files above the cgroup v2 mount root must never be read.
        for outside in [&root.0, &root.0.join("sys"), &sys_fs] {
            std::fs::write(outside.join("memory.max"), "1\n").unwrap();
            std::fs::write(outside.join("pids.max"), "1\n").unwrap();
            std::fs::write(outside.join("pids.current"), "0\n").unwrap();
        }
        // Limits inside the cgroup v2 hierarchy (including mount_root for containers).
        std::fs::write(mount_root.join("memory.max"), "1000\n").unwrap();
        std::fs::write(mount_root.join("pids.max"), "50\n").unwrap();
        std::fs::write(mount_root.join("pids.current"), "10\n").unwrap();
        std::fs::write(slice.join("memory.max"), "500\n").unwrap();
        std::fs::write(slice.join("pids.max"), "max\n").unwrap();
        std::fs::write(scope.join("memory.max"), "800\n").unwrap();
        std::fs::write(scope.join("pids.max"), "100\n").unwrap();
        std::fs::write(scope.join("pids.current"), "20\n").unwrap();

        let mountinfo = format!(
            "28 22 0:26 / {} rw,nosuid - cgroup2 cgroup2 rw\n",
            mount_root.display()
        );
        assert_eq!(
            cgroup_limits_from(&mountinfo, "0::/user.slice/app.scope"),
            Some((Some(500), Some(40)))
        );
        // Container/root cgroup case (`directory == mount_root`).
        assert_eq!(
            cgroup_limits_from(&mountinfo, "0::/"),
            Some((Some(1000), Some(40)))
        );
    }

    #[test]
    fn read_proc_file_reads_real_procfs_and_large_files() {
        let mountinfo = read_proc_file(
            std::path::Path::new("/proc/self/mountinfo"),
            PROC_MOUNTINFO_CAPACITY,
        )
        .unwrap();
        assert!(!mountinfo.is_empty());
        let cgroup = read_proc_file(
            std::path::Path::new("/proc/self/cgroup"),
            PROC_CGROUP_CAPACITY,
        )
        .unwrap();
        assert!(!cgroup.is_empty());

        // Verify multi-chunk reads (> 8 KiB) work cleanly.
        let tmp = TempDir::new("large");
        let path = tmp.0.join("large-mountinfo");
        let payload = "x".repeat(20_000);
        std::fs::write(&path, &payload).unwrap();
        assert_eq!(
            read_proc_file(&path, PROC_MOUNTINFO_CAPACITY).unwrap(),
            payload
        );
    }
}
