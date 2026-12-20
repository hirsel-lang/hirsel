//! A worker executable bound to one argv and pinned to its content digest.
//!
//! The supervisor verifies a pinned worker before it takes a seat, opens a job
//! or writes a byte of the request, and refuses a missing or substituted
//! executable. The confined spawn then executes only that canonical path:
//! Landlock admits exec of the worker and nothing else.
//!
//! The pin defends the installation at rest. A writer that can replace the
//! file between verification and `execve` can equally replace `hirsel`.
use crate::{Refusal, unavailable};
use hirsel_core_ids::ContentHash;
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The domain of [`worker_digest`].
pub const WORKER_DIGEST_DOMAIN: &str = "hirsel.worker.v1";

/// A worker executable at `path` whose bytes must hash to `digest`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedWorker {
    pub path: PathBuf,
    pub digest: ContentHash,
}

pub(crate) fn read_pin(path: &Path) -> io::Result<ContentHash> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let mut digest = [0; 32];
    file.read_exact(&mut digest)?;
    if digest == [0; 32] || file.read(&mut [0])? != 0 {
        return Err(io::Error::other(format!("invalid pin {}", path.display())));
    }
    Ok(ContentHash(digest))
}

/// The pin of the executable at `path`: its bytes under [`WORKER_DIGEST_DOMAIN`].
pub fn worker_digest(path: &Path) -> std::io::Result<ContentHash> {
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    digest_of(&mut file, length)
}

fn digest_of(file: &mut std::fs::File, length: u64) -> std::io::Result<ContentHash> {
    ContentHash::of_stream(WORKER_DIGEST_DOMAIN, length, |out| {
        std::io::copy(&mut file.take(length), out)?;
        Ok(())
    })
}

/// The file identity a verification covers. Any write to the file changes its
/// `ctime`, which no caller can set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Identity {
    dev: u64,
    ino: u64,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl Identity {
    fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
            size: metadata.size(),
            mtime: (metadata.mtime(), metadata.mtime_nsec()),
            ctime: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

pub(crate) struct Pinned {
    worker: PinnedWorker,
    arg: &'static str,
    verified: Mutex<Option<(PathBuf, Identity)>>,
}

impl Pinned {
    pub(crate) fn new(arg: &'static str, worker: PinnedWorker) -> Self {
        Self {
            worker,
            arg,
            verified: Mutex::new(None),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.worker.path
    }

    /// The canonical path of the pinned executable, once its bytes match the pin.
    pub(crate) fn verify(&self) -> Result<PathBuf, Refusal> {
        let refuse = |what: String| {
            unavailable(format!(
                "pinned {} worker {}: {what}",
                self.arg,
                self.worker.path.display()
            ))
        };
        let path = std::fs::canonicalize(&self.worker.path)
            .map_err(|error| refuse(format!("missing: {error}")))?;
        let mut file =
            std::fs::File::open(&path).map_err(|error| refuse(format!("missing: {error}")))?;
        let metadata = file
            .metadata()
            .map_err(|error| refuse(format!("missing: {error}")))?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err(refuse("not an executable file".into()));
        }
        let identity = Identity::of(&metadata);
        let mut verified = self.verified.lock().unwrap_or_else(|e| e.into_inner());
        if verified.as_ref() == Some(&(path.clone(), identity)) {
            return Ok(path);
        }
        *verified = None;
        let digest = digest_of(&mut file, identity.size)
            .map_err(|error| refuse(format!("unreadable: {error}")))?;
        let after = file
            .metadata()
            .map_err(|error| refuse(format!("unreadable: {error}")))?;
        if Identity::of(&after) != identity {
            return Err(refuse("changed while it was verified".into()));
        }
        if digest != self.worker.digest {
            return Err(refuse(format!(
                "substituted: digest {digest} is not the pinned {}",
                self.worker.digest
            )));
        }
        *verified = Some((path.clone(), identity));
        Ok(path)
    }
}
